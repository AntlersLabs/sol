//! Local JSON persistence for Sol: `<data dir>/store.json`, written atomically.

use std::fs;
use std::path::{Path, PathBuf};

use rune::dirs::AppDirs;

use crate::model::{SCHEMA_VERSION, Store};

pub const APP_ID: &str = "sol";
pub const FILE_NAME: &str = "store.json";
const BACKUP_NAME: &str = "store.json.bak";
const TEMP_NAME: &str = "store.json.tmp";

/// Result of loading the store: always a usable store, plus an optional user-facing notice
/// (for example when a corrupt file had to be backed up and replaced with seed data).
#[derive(Debug)]
pub struct Loaded {
    pub store: Store,
    pub notice: Option<String>,
}

/// Where Sol keeps its data file. On Linux this is `$XDG_DATA_HOME/sol/store.json`
/// (`~/.local/share/sol/store.json`); on Windows `%APPDATA%\\sol\\store.json`.
#[derive(Clone, Debug)]
pub struct Storage {
    data_dir: PathBuf,
    file: PathBuf,
    backup: PathBuf,
    temp: PathBuf,
}

impl Storage {
    /// Storage in the current user's data folder (honours `RUNE_DIRS_ROOT`).
    pub fn for_current_user() -> Self {
        let dirs = AppDirs::new(APP_ID)
            .unwrap_or_else(|| AppDirs::rooted(std::env::temp_dir().join("sol-data"), APP_ID));
        Self::in_dir(dirs.data().to_path_buf())
    }

    /// Storage rooted at an explicit folder (used by tests and portable setups).
    pub fn in_dir(data_dir: impl Into<PathBuf>) -> Self {
        let data_dir = data_dir.into();
        Storage {
            file: data_dir.join(FILE_NAME),
            backup: data_dir.join(BACKUP_NAME),
            temp: data_dir.join(TEMP_NAME),
            data_dir,
        }
    }

    pub fn data_dir(&self) -> &Path {
        &self.data_dir
    }

    pub fn file(&self) -> &Path {
        &self.file
    }

    /// Loads the store. A missing file starts with the minimal fresh-install store (one welcome
    /// page, no sample to-dos or alarms); a corrupt or newer-schema file is copied to
    /// store.json.bak and replaced with that fresh store, with a notice explaining why.
    pub fn load(&self, now_ms: i64) -> Loaded {
        let bytes = match fs::read(&self.file) {
            Ok(bytes) => bytes,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
                return Loaded {
                    store: Store::fresh(now_ms),
                    notice: None,
                };
            }
            Err(err) => {
                return Loaded {
                    store: Store::fresh(now_ms),
                    notice: Some(format!("Couldn't read saved data ({err}); started fresh.")),
                };
            }
        };
        match serde_json::from_slice::<Store>(&bytes) {
            Ok(mut store) if store.schema <= SCHEMA_VERSION => {
                store.repair();
                Loaded {
                    store,
                    notice: None,
                }
            }
            Ok(store) => {
                let detail = format!(
                    "Saved data uses a newer format (schema {}); kept a backup and started fresh.",
                    store.schema
                );
                self.quarantine(&detail, now_ms)
            }
            Err(err) => {
                let detail = format!(
                    "Saved data couldn't be read ({err}); kept a backup and started fresh."
                );
                self.quarantine(&detail, now_ms)
            }
        }
    }

    fn quarantine(&self, detail: &str, now_ms: i64) -> Loaded {
        let _ = fs::copy(&self.file, &self.backup);
        Loaded {
            store: Store::fresh(now_ms),
            notice: Some(format!("{detail} Backup: {}", self.backup.display())),
        }
    }

    /// Writes the store atomically: serialize, write to a temp file in the same folder, rename.
    pub fn save(&self, store: &Store) -> Result<(), String> {
        fs::create_dir_all(&self.data_dir)
            .map_err(|e| format!("Couldn't create {}: {e}", self.data_dir.display()))?;
        let json = serde_json::to_vec_pretty(store)
            .map_err(|e| format!("Couldn't serialize data: {e}"))?;
        fs::write(&self.temp, &json)
            .map_err(|e| format!("Couldn't write {}: {e}", self.temp.display()))?;
        fs::rename(&self.temp, &self.file)
            .map_err(|e| format!("Couldn't replace {}: {e}", self.file.display()))?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Priority, demo_now_ms};
    use std::sync::atomic::{AtomicU32, Ordering};

    static NEXT: AtomicU32 = AtomicU32::new(0);

    struct TempDir(PathBuf);
    impl TempDir {
        fn new(tag: &str) -> Self {
            let n = NEXT.fetch_add(1, Ordering::Relaxed);
            let path =
                std::env::temp_dir().join(format!("sol-test-{tag}-{}-{n}", std::process::id()));
            let _ = fs::remove_dir_all(&path);
            fs::create_dir_all(&path).unwrap();
            TempDir(path)
        }
    }
    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn missing_file_seeds_fresh_content() {
        let tmp = TempDir::new("missing");
        let storage = Storage::in_dir(tmp.0.join("data"));
        let loaded = storage.load(demo_now_ms());
        assert!(loaded.notice.is_none());
        assert_eq!(loaded.store.notes.len(), 1, "only the welcome page");
        assert_eq!(loaded.store.notes[0].title, "Welcome to Sol");
        assert!(
            loaded.store.todos.is_empty(),
            "no demo to-dos on a fresh install"
        );
        assert!(
            loaded.store.alarms.is_empty(),
            "no demo alarms on a fresh install"
        );
        assert!(!storage.file().exists(), "loading must not create files");
    }

    #[test]
    fn save_then_load_round_trips_exactly() {
        let tmp = TempDir::new("roundtrip");
        let storage = Storage::in_dir(&tmp.0);
        let mut store = Store::seeded(demo_now_ms());
        store.settings.volume = 42;
        store.settings.theme = crate::model::ThemePref::Light;
        store.add_note(1, "Saved note", "Body **bold**\n");
        store.toggle_todo(store.todos[0].id, 5);
        store.alarms[0].priority = Priority::Critical;
        storage.save(&store).unwrap();
        assert!(storage.file().exists());
        assert!(!tmp.0.join(TEMP_NAME).exists(), "temp file is renamed away");
        let loaded = storage.load(0);
        assert!(loaded.notice.is_none());
        assert_eq!(loaded.store, store);
        // Overwriting an existing file works and is reflected on the next load.
        store.settings.volume = 13;
        storage.save(&store).unwrap();
        assert_eq!(storage.load(0).store.settings.volume, 13);
    }

    #[test]
    fn corrupt_file_is_backed_up_and_replaced_with_seed() {
        let tmp = TempDir::new("corrupt");
        let storage = Storage::in_dir(&tmp.0);
        fs::write(storage.file(), b"{ this is not json").unwrap();
        let loaded = storage.load(demo_now_ms());
        let notice = loaded.notice.expect("notice for corrupt data");
        assert!(
            notice.contains("backup"),
            "notice should mention the backup: {notice}"
        );
        assert!(tmp.0.join(BACKUP_NAME).exists());
        assert_eq!(
            fs::read(tmp.0.join(BACKUP_NAME)).unwrap(),
            b"{ this is not json"
        );
        assert!(
            !loaded.store.notes.is_empty(),
            "usable seed content is returned"
        );
    }

    #[test]
    fn newer_schema_is_quarantined() {
        let tmp = TempDir::new("newer");
        let storage = Storage::in_dir(&tmp.0);
        let mut store = Store::seeded(demo_now_ms());
        store.schema = SCHEMA_VERSION + 7;
        fs::write(storage.file(), serde_json::to_vec(&store).unwrap()).unwrap();
        let loaded = storage.load(demo_now_ms());
        assert!(
            loaded
                .notice
                .as_deref()
                .unwrap_or("")
                .contains("newer format")
        );
        assert!(tmp.0.join(BACKUP_NAME).exists());
        assert_eq!(loaded.store.schema, SCHEMA_VERSION);
    }

    #[test]
    fn loading_repairs_out_of_range_values() {
        let tmp = TempDir::new("repair");
        let storage = Storage::in_dir(&tmp.0);
        let mut store = Store::seeded(demo_now_ms());
        store.next_id = 1;
        store.settings.volume = 250;
        fs::write(storage.file(), serde_json::to_vec(&store).unwrap()).unwrap();
        let loaded = storage.load(demo_now_ms());
        assert!(loaded.notice.is_none());
        assert_eq!(loaded.store.settings.volume, 100);
        assert!(loaded.store.next_id > 10);
    }
}
