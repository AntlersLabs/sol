//! Per-page local revision history stored next to `store.json` in `history.json`.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::model::Note;

const FILE_NAME: &str = "history.json";
const MAX_REVISIONS_PER_PAGE: usize = 50;
const MAX_PAGE_BYTES: usize = 2_000_000;
/// Automatic snapshots while editing are throttled to at most one per minute.
pub const AUTO_SNAPSHOT_INTERVAL_MS: i64 = 60_000;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PageRevision {
    pub at_ms: i64,
    pub title: String,
    pub body: String,
    #[serde(default)]
    pub reason: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
struct HistoryFile {
    #[serde(default = "default_version")]
    version: u32,
    #[serde(default)]
    pages: BTreeMap<String, Vec<PageRevision>>,
}

fn default_version() -> u32 {
    1
}

#[derive(Clone, Debug)]
pub struct HistoryStore {
    file: Option<PathBuf>,
    file_data: HistoryFile,
}

impl Default for HistoryStore {
    fn default() -> Self {
        Self::memory()
    }
}

impl HistoryStore {
    /// In-memory history used by headless/demo/test runs.
    pub fn memory() -> Self {
        HistoryStore {
            file: None,
            file_data: HistoryFile {
                version: 1,
                pages: BTreeMap::new(),
            },
        }
    }

    pub fn in_dir(data_dir: impl Into<PathBuf>) -> Self {
        let dir = data_dir.into();
        let file = dir.join(FILE_NAME);
        let file_data = fs::read(&file)
            .ok()
            .and_then(|bytes| serde_json::from_slice::<HistoryFile>(&bytes).ok())
            .unwrap_or_default();
        HistoryStore {
            file: Some(file),
            file_data,
        }
    }

    pub fn file(&self) -> Option<&Path> {
        self.file.as_deref()
    }

    fn save(&self) {
        let Some(file) = &self.file else {
            return;
        };
        if let Some(parent) = file.parent() {
            let _ = fs::create_dir_all(parent);
        }
        if let Ok(json) = serde_json::to_vec_pretty(&self.file_data) {
            let tmp = file.with_extension("json.tmp");
            if fs::write(&tmp, &json).is_ok() {
                let _ = fs::rename(&tmp, file);
                #[cfg(unix)]
                {
                    use std::os::unix::fs::PermissionsExt;
                    let _ = fs::set_permissions(file, fs::Permissions::from_mode(0o600));
                }
            }
        }
    }

    /// Revisions for one page, newest first.
    pub fn revisions(&self, key: &str) -> Vec<PageRevision> {
        let mut out = self.file_data.pages.get(key).cloned().unwrap_or_default();
        out.reverse();
        out
    }

    pub fn count(&self, key: &str) -> usize {
        self.file_data.pages.get(key).map(|v| v.len()).unwrap_or(0)
    }

    /// Records a snapshot. Automatic snapshots (`reason == "auto"`) are throttled unless forced or
    /// the content changed after a long pause, and identical consecutive content is skipped.
    pub fn record(
        &mut self,
        key: &str,
        title: &str,
        body: &str,
        at_ms: i64,
        reason: &str,
        force: bool,
    ) -> bool {
        let entry = self.file_data.pages.entry(key.to_string()).or_default();
        if let Some(last) = entry.last() {
            if last.title == title && last.body == body && !force {
                return false;
            }
            if reason == "auto"
                && !force
                && at_ms.saturating_sub(last.at_ms) < AUTO_SNAPSHOT_INTERVAL_MS
            {
                return false;
            }
        }
        entry.push(PageRevision {
            at_ms,
            title: title.to_string(),
            body: body.to_string(),
            reason: reason.to_string(),
        });
        if entry.len() > MAX_REVISIONS_PER_PAGE {
            let excess = entry.len() - MAX_REVISIONS_PER_PAGE;
            entry.drain(0..excess);
        }
        while entry.len() > 2
            && entry
                .iter()
                .map(|r| r.title.len() + r.body.len())
                .sum::<usize>()
                > MAX_PAGE_BYTES
        {
            entry.remove(0);
        }
        self.save();
        true
    }

    pub fn record_note(
        &mut self,
        key: &str,
        note: &Note,
        at_ms: i64,
        reason: &str,
        force: bool,
    ) -> bool {
        let key = key.to_string();
        let title = note.title.clone();
        let body = note.body.clone();
        // Borrow entry after cloning fields to avoid a double mutable borrow in record().
        let _ = &key;
        self.record(&key, &title, &body, at_ms, reason, force)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::Ordering;

    static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

    fn temp_dir(tag: &str) -> PathBuf {
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        std::env::temp_dir().join(format!("sol-history-{tag}-{}-{n}", std::process::id()))
    }

    #[test]
    fn records_throttles_dedupes_caps_and_persists() {
        let dir = temp_dir("persist");
        let mut h = HistoryStore::in_dir(&dir);
        assert!(h.record("1", "Title", "one", 1_000, "auto", false));
        assert!(
            !h.record("1", "Title", "one", 61_000, "auto", false),
            "identical skipped"
        );
        assert!(
            !h.record("1", "Title", "two", 30_000, "auto", false),
            "auto throttled"
        );
        assert!(h.record("1", "Title", "two", 61_001, "auto", false));
        assert!(h.record("1", "Title", "three", 62_000, "trash", true));
        let revisions = h.revisions("1");
        assert_eq!(revisions.len(), 3);
        assert_eq!(revisions[0].body, "three");
        assert_eq!(revisions[0].reason, "trash");
        assert_eq!(revisions[2].body, "one");

        let loaded = HistoryStore::in_dir(&dir);
        assert_eq!(loaded.revisions("1"), revisions);

        for i in 0..60 {
            h.record("2", "Long", &format!("body {i}"), 100_000 + i, "auto", true);
        }
        assert_eq!(h.count("2"), MAX_REVISIONS_PER_PAGE);
        let _ = fs::remove_dir_all(&dir);
    }
}
