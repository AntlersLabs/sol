//! Local attachment storage: content-addressed under `<data dir>/attachments/<sha256>`.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

use crate::model::{AttachmentMeta, Store};

pub const DIR_NAME: &str = "attachments";
pub const MAX_IMAGE_BYTES: usize = 10 * 1024 * 1024;
pub const MAX_FILE_BYTES: usize = 25 * 1024 * 1024;
pub const GC_AGE_MS: i64 = 7 * 24 * 60 * 60 * 1000;

pub fn dir(data_dir: &Path) -> PathBuf {
    data_dir.join(DIR_NAME)
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    format!("{:x}", hasher.finalize())
}

pub fn sanitize_name(name: &str) -> String {
    let base = name
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(name)
        .chars()
        .filter(|c| !c.is_control())
        .collect::<String>();
    let trimmed = base.trim();
    if trimmed.is_empty() {
        "file".to_string()
    } else {
        trimmed.chars().take(160).collect()
    }
}

pub fn mime_from_name(name: &str) -> &'static str {
    let lower = name.to_ascii_lowercase();
    let ext = lower.rsplit('.').next().unwrap_or("");
    match ext {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "svg" => "image/svg+xml",
        "pdf" => "application/pdf",
        "txt" => "text/plain",
        "md" | "markdown" => "text/markdown",
        "zip" => "application/zip",
        "json" => "application/json",
        _ => "application/octet-stream",
    }
}

pub fn is_image_mime(mime: &str) -> bool {
    matches!(
        mime.to_ascii_lowercase().as_str(),
        "image/png" | "image/jpeg" | "image/gif" | "image/webp"
    )
}

pub fn is_safe_image_mime(mime: &str) -> bool {
    is_image_mime(mime)
}

/// Checks size limits for a new attachment.
pub fn validate_size(mime: &str, bytes: &[u8]) -> Result<(), String> {
    if is_image_mime(mime) {
        if bytes.len() > MAX_IMAGE_BYTES {
            return Err("Images can be up to 10 MB.".into());
        }
    } else if bytes.len() > MAX_FILE_BYTES {
        return Err("Files can be up to 25 MB.".into());
    }
    Ok(())
}

/// Ingest bytes into the local attachment store. Deduplicates by owner/content hash; writes the
/// content-addressed blob when a storage directory is available.
pub fn ingest(
    store: &mut Store,
    data_dir: Option<&Path>,
    name: &str,
    mime: &str,
    bytes: &[u8],
    now_ms: i64,
) -> Result<AttachmentMeta, String> {
    let name = sanitize_name(name);
    let mime = {
        let cleaned: String = mime
            .split(';')
            .next()
            .unwrap_or("")
            .trim()
            .to_ascii_lowercase();
        if cleaned.is_empty() {
            mime_from_name(&name).to_string()
        } else {
            cleaned
        }
    };
    validate_size(&mime, bytes)?;
    let sha = sha256_hex(bytes);
    if let Some(existing) = store
        .attachments
        .values()
        .find(|meta| meta.sha256 == sha && meta.mime == mime)
    {
        return Ok(existing.clone());
    }
    let id = uuid::Uuid::new_v4().to_string();
    let meta = AttachmentMeta {
        id: id.clone(),
        name,
        mime,
        size: bytes.len() as u64,
        sha256: sha.clone(),
        created_ms: now_ms,
        remote_id: None,
        remote_owner_user_id: None,
        remote_page_id: None,
    };
    if let Some(dir) = data_dir {
        let dir = dir.join(DIR_NAME);
        fs::create_dir_all(&dir).map_err(|e| format!("Couldn't create attachments folder: {e}"))?;
        let path = dir.join(&sha);
        if !path.exists() {
            let tmp = dir.join(format!("{sha}.tmp"));
            let mut file =
                fs::File::create(&tmp).map_err(|e| format!("Couldn't store attachment: {e}"))?;
            file.write_all(bytes)
                .map_err(|e| format!("Couldn't store attachment: {e}"))?;
            let _ = file.flush();
            fs::rename(&tmp, &path).map_err(|e| format!("Couldn't store attachment: {e}"))?;
        }
    }
    store.attachments.insert(id, meta.clone());
    Ok(meta)
}

pub fn read_bytes(data_dir: &Path, meta: &AttachmentMeta) -> Result<Vec<u8>, String> {
    let path = dir(data_dir).join(&meta.sha256);
    fs::read(&path).map_err(|_| format!("Couldn't load {}", meta.name))
}

/// Collects every attachment id referenced by `sol-attachment://<id>` across all notes,
/// including trashed pages (so restoring a page keeps its files).
pub fn referenced_ids(store: &Store) -> std::collections::HashSet<String> {
    let mut ids = std::collections::HashSet::new();
    for note in &store.notes {
        collect_refs(&note.body, &mut ids);
    }
    for meta in store.attachments.values() {
        if let Some(remote_id) = &meta.remote_id {
            let _ = remote_id;
        }
    }
    ids
}

pub fn collect_refs(text: &str, ids: &mut std::collections::HashSet<String>) {
    let mut rest = text;
    while let Some(pos) = rest.find("sol-attachment://") {
        let after = &rest[pos + "sol-attachment://".len()..];
        let end = after
            .find(|c: char| !(c.is_ascii_alphanumeric() || c == '-'))
            .unwrap_or(after.len());
        if end > 0 {
            ids.insert(after[..end].to_string());
        }
        rest = &after[end.max(1)..];
    }
}

/// Removes unreferenced attachment metadata and blobs older than the grace period.
pub fn gc_unreferenced(store: &mut Store, data_dir: Option<&Path>, now_ms: i64) -> usize {
    let referenced = referenced_ids(store);
    let stale: Vec<String> = store
        .attachments
        .iter()
        .filter(|(id, meta)| {
            !referenced.contains(*id) && now_ms.saturating_sub(meta.created_ms) > GC_AGE_MS
        })
        .map(|(id, _)| id.clone())
        .collect();
    for id in &stale {
        if let Some(meta) = store.attachments.remove(id)
            && let Some(dir) = data_dir
        {
            let still_used = store.attachments.values().any(|m| m.sha256 == meta.sha256);
            if !still_used {
                let _ = fs::remove_file(dir.join(DIR_NAME).join(&meta.sha256));
            }
        }
    }
    stale.len()
}

pub fn alt_text(meta: &AttachmentMeta) -> String {
    meta.name
        .rsplit_once('.')
        .map(|(stem, _)| stem.to_string())
        .filter(|stem| !stem.trim().is_empty())
        .unwrap_or_else(|| meta.name.clone())
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Note, Store};

    static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

    fn temp_dir(tag: &str) -> PathBuf {
        let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("sol-att-{tag}-{}-{n}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn ingest_dedupes_writes_and_reads_bytes() {
        let dir = temp_dir("ingest");
        let mut store = Store::empty();
        let bytes = b"hello attachment";
        let a = ingest(
            &mut store,
            Some(&dir),
            "notes//../My Report.txt",
            "text/plain",
            bytes,
            10,
        )
        .unwrap();
        assert_eq!(a.name, "My Report.txt");
        assert_eq!(a.size, bytes.len() as u64);
        assert_eq!(a.mime, "text/plain");
        assert_eq!(store.attachments.len(), 1);
        assert!(dir.join(DIR_NAME).join(&a.sha256).exists());
        assert_eq!(read_bytes(&dir, &a).unwrap(), bytes);

        let again = ingest(&mut store, Some(&dir), "Copy.txt", "text/plain", bytes, 20).unwrap();
        assert_eq!(again.id, a.id, "same content reuses metadata");
        assert_eq!(store.attachments.len(), 1);

        let inferred = ingest(&mut store, None, "Photo.PNG", "", b"not-a-real-png", 30).unwrap();
        assert_eq!(inferred.mime, "image/png");
        assert_eq!(mime_from_name("a.JPG"), "image/jpeg");
        assert!(is_image_mime("image/webp"));
        assert!(!is_image_mime("image/svg+xml"));
        assert_eq!(sanitize_name("  "), "file");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn size_limits_and_gc_behavior() {
        let dir = temp_dir("gc");
        let mut store = Store::empty();
        assert!(validate_size("image/png", &vec![0u8; MAX_IMAGE_BYTES + 1]).is_err());
        assert!(validate_size("application/pdf", &vec![0u8; MAX_FILE_BYTES + 1]).is_err());
        assert!(validate_size("text/plain", b"ok").is_ok());

        let old = ingest(&mut store, Some(&dir), "old.txt", "text/plain", b"old", 1).unwrap();
        let referenced =
            ingest(&mut store, Some(&dir), "keep.txt", "text/plain", b"keep", 1).unwrap();
        let recent = ingest(
            &mut store,
            Some(&dir),
            "new.txt",
            "text/plain",
            b"new",
            999_999_999,
        )
        .unwrap();
        let mut trashed = Note {
            id: 1,
            title: "Trashed".into(),
            body: format!("![keep](sol-attachment://{})", referenced.id),
            pinned: false,
            created_ms: 1,
            updated_ms: 1,
            group_id: None,
            order: 0,
            trashed_ms: Some(1),
            trashed_by: None,
        };
        trashed.trashed_ms = Some(1);
        store.notes.push(trashed);
        let removed = gc_unreferenced(&mut store, Some(&dir), 1_000_000_000);
        assert_eq!(
            removed, 1,
            "old unreferenced removed; referenced + recent kept"
        );
        assert!(!store.attachments.contains_key(&old.id));
        assert!(!dir.join(DIR_NAME).join(&old.sha256).exists());
        assert!(
            store.attachments.contains_key(&referenced.id),
            "trashed page ref keeps blob"
        );
        assert!(store.attachments.contains_key(&recent.id));
        let _ = fs::remove_dir_all(&dir);
    }
}
