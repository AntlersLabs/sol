//! Markdown import/export and stored-ZIP bundles (no external crates).

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use chrono::{Local, TimeZone};

use crate::attachments;
use crate::model::{AttachmentMeta, GroupKind, Note, Store};

pub const WORKSPACE_JSON: &str = "workspace.json";

#[derive(Clone, Debug)]
pub struct ImportSource {
    pub name: String,
    pub base_dir: Option<PathBuf>,
    pub bytes: Vec<u8>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ImportResult {
    pub imported: usize,
    pub attachments: usize,
    pub skipped: usize,
    pub first_note_id: Option<u64>,
}

fn extension(name: &str) -> String {
    Path::new(name)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase()
}

fn file_stem(name: &str) -> String {
    Path::new(name)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or(name)
        .trim()
        .to_string()
}

fn safe_zip_path(raw: &str) -> Option<String> {
    let normalized = raw.replace('\\', "/");
    if normalized.starts_with('/') || normalized.contains('\0') {
        return None;
    }
    let mut parts = Vec::new();
    for part in normalized.split('/') {
        match part {
            "" | "." => {}
            ".." => return None,
            p if p.contains(':') => return None,
            p => parts.push(p),
        }
    }
    if parts.is_empty() {
        None
    } else {
        Some(parts.join("/"))
    }
}

fn relative_join(dir: &str, rel: &str) -> Option<String> {
    let rel = rel.replace('\\', "/");
    if rel.starts_with('/') || rel.contains("://") || rel.starts_with("data:") || rel.contains('\0')
    {
        return None;
    }
    let mut parts: Vec<&str> = Vec::new();
    for base in dir.split('/').filter(|p| !p.is_empty()) {
        parts.push(base);
    }
    for part in rel.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            p if p.contains(':') => return None,
            p => parts.push(p),
        }
    }
    if parts.is_empty() {
        None
    } else {
        Some(parts.join("/"))
    }
}

fn split_frontmatter(text: &str) -> (HashMap<String, String>, String) {
    let normalized = text.strip_prefix('\u{feff}').unwrap_or(text);
    if let Some(rest) = normalized
        .strip_prefix("---\n")
        .or_else(|| normalized.strip_prefix("---\r\n"))
    {
        let mut meta = HashMap::new();
        let mut offset = 0usize;
        let mut end = None;
        for line in rest.split_inclusive('\n') {
            offset += line.len();
            let trimmed = line.trim();
            if trimmed == "---" || trimmed == "..." {
                end = Some(offset);
                break;
            }
            if let Some((key, value)) = trimmed.split_once(':') {
                let value = value.trim().trim_matches('"');
                meta.insert(key.trim().to_ascii_lowercase(), value.to_string());
            }
        }
        if let Some(end) = end {
            let body = rest[end..].trim_start_matches(['\r', '\n']).to_string();
            return (meta, body);
        }
    }
    (HashMap::new(), normalized.to_string())
}

fn parse_frontmatter_ms(value: Option<&String>, fallback: i64) -> i64 {
    let Some(value) = value else { return fallback };
    if let Ok(ms) = value.parse::<i64>() {
        return ms;
    }
    if let Ok(date) = chrono::NaiveDate::parse_from_str(value, "%Y-%m-%d")
        && let Some(naive) = date.and_hms_opt(0, 0, 0)
        && let Some(local) = Local.from_local_datetime(&naive).earliest()
    {
        return local.timestamp_millis();
    }
    fallback
}

fn first_h1(body: &str) -> Option<String> {
    for line in body.lines() {
        if let Some(title) = line.trim().strip_prefix("# ") {
            let title = title.trim();
            if !title.is_empty() {
                return Some(title.to_string());
            }
        }
    }
    None
}

/// Rewrites image links whose URL resolves to a replacement. Non-resolving links stay literal.
pub fn rewrite_images(body: &str, mut resolve: impl FnMut(&str) -> Option<String>) -> String {
    let mut out = String::with_capacity(body.len());
    let mut rest = body;
    while let Some(start) = rest.find("![") {
        out.push_str(&rest[..start]);
        let candidate = &rest[start..];
        let Some(alt_end) = candidate.find("](") else {
            out.push_str(candidate);
            return out;
        };
        let after = &candidate[alt_end + 2..];
        let Some(close) = after.find(')') else {
            out.push_str(candidate);
            return out;
        };
        let url = &after[..close];
        let full_len = alt_end + 2 + close + 1;
        if let Some(replacement) = resolve(url) {
            out.push_str(&candidate[..alt_end + 2]);
            out.push_str(&replacement);
            out.push(')');
        } else {
            out.push_str(&candidate[..full_len]);
        }
        rest = &candidate[full_len..];
    }
    out.push_str(rest);
    out
}

fn import_document_images(
    store: &mut Store,
    data_dir: Option<&Path>,
    body: &str,
    mut load: impl FnMut(&str) -> Option<(String, Vec<u8>)>,
    now_ms: i64,
    attachment_count: &mut usize,
) -> String {
    rewrite_images(body, |url| {
        if url.starts_with("http://")
            || url.starts_with("https://")
            || url.starts_with("data:")
            || url.starts_with("sol-attachment://")
            || url.trim().is_empty()
        {
            return None;
        }
        let (name, bytes) = load(url)?;
        let mime = attachments::mime_from_name(&name);
        let before = store.attachments.len();
        match attachments::ingest(store, data_dir, &name, mime, &bytes, now_ms) {
            Ok(meta) => {
                if store.attachments.len() > before {
                    *attachment_count += 1;
                }
                Some(format!("sol-attachment://{}", meta.id))
            }
            Err(_) => None,
        }
    })
}

fn unique_title(store: &Store, base: &str) -> String {
    let base = if base.trim().is_empty() {
        "Untitled".to_string()
    } else {
        base.trim().to_string()
    };
    if !store.notes.iter().any(|n| n.title == base) {
        return base;
    }
    let mut candidate = format!("{base} (imported)");
    let mut n = 2;
    while store.notes.iter().any(|n| n.title == candidate) {
        candidate = format!("{base} (imported {n})");
        n += 1;
    }
    candidate
}

fn group_id_for_name(store: &mut Store, name: &str, now_ms: i64) -> Option<u64> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return None;
    }
    if let Some(group) = store
        .groups
        .iter()
        .find(|g| g.name.eq_ignore_ascii_case(trimmed))
    {
        return Some(group.id);
    }
    Some(store.add_group(GroupKind::Pages, now_ms, trimmed))
}

pub fn import_sources(
    store: &mut Store,
    data_dir: Option<&Path>,
    now_ms: i64,
    sources: Vec<ImportSource>,
) -> ImportResult {
    let mut result = ImportResult::default();
    type DocumentTask = (
        String,
        Option<String>,
        String,
        Option<PathBuf>,
        HashMap<String, Vec<u8>>,
    );
    let mut docs: Vec<DocumentTask> = Vec::new();
    for source in sources {
        let ext = extension(&source.name);
        if ext == "zip" {
            match zip_read(&source.bytes) {
                Ok(entries) => {
                    let map: HashMap<String, Vec<u8>> = entries.into_iter().collect();
                    for (name, bytes) in &map {
                        let ext = extension(name);
                        if matches!(ext.as_str(), "md" | "markdown" | "txt") {
                            let text = String::from_utf8_lossy(bytes).into_owned();
                            let dir = Path::new(name)
                                .parent()
                                .and_then(|p| p.to_str())
                                .unwrap_or("")
                                .replace('\\', "/");
                            let entry_name = Path::new(name)
                                .file_name()
                                .and_then(|n| n.to_str())
                                .unwrap_or(name)
                                .to_string();
                            docs.push((
                                entry_name,
                                if dir.is_empty() { None } else { Some(dir) },
                                text,
                                None,
                                map.clone(),
                            ));
                        }
                    }
                }
                Err(_) => result.skipped += 1,
            }
        } else if matches!(ext.as_str(), "md" | "markdown" | "txt") {
            let text = String::from_utf8_lossy(&source.bytes).into_owned();
            docs.push((
                source.name.clone(),
                None,
                text,
                source.base_dir.clone(),
                HashMap::new(),
            ));
        } else {
            result.skipped += 1;
        }
    }

    for (name, zip_dir, text, base_dir, zip_entries) in docs {
        let (meta, body) = split_frontmatter(&text);
        let display_name = Path::new(&name)
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or(&name)
            .to_string();
        let stem = file_stem(&display_name);
        let title = meta
            .get("title")
            .filter(|t| !t.trim().is_empty())
            .cloned()
            .or_else(|| first_h1(&body))
            .unwrap_or(stem);
        let pinned = matches!(
            meta.get("pinned")
                .map(|s| s.to_ascii_lowercase())
                .as_deref(),
            Some("true" | "yes" | "1")
        );
        let group_name = meta
            .get("group")
            .filter(|g| !g.trim().is_empty())
            .cloned()
            .or_else(|| {
                zip_dir.as_ref().and_then(|dir| {
                    dir.rsplit('/')
                        .next()
                        .filter(|s| !s.is_empty())
                        .map(str::to_string)
                })
            });
        let group_id = group_name
            .as_deref()
            .and_then(|g| group_id_for_name(store, g, now_ms));
        let mut attachments_here = 0usize;
        let body = if zip_entries.is_empty() {
            let load_fs = |url: &str| -> Option<(String, Vec<u8>)> {
                let base = base_dir.as_ref()?;
                let rel = url.replace('\\', "/");
                if rel.starts_with('/') || rel.contains("://") {
                    return None;
                }
                let path = base.join(&rel);
                let bytes = std::fs::read(&path).ok()?;
                let file_name = path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("image")
                    .to_string();
                Some((file_name, bytes))
            };
            import_document_images(
                store,
                data_dir,
                &body,
                load_fs,
                now_ms,
                &mut attachments_here,
            )
        } else {
            let load_zip = |url: &str| -> Option<(String, Vec<u8>)> {
                let rel = relative_join(zip_dir.as_deref().unwrap_or(""), url)?;
                let bytes = zip_entries.get(&rel)?.clone();
                let file_name = Path::new(&rel)
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("image")
                    .to_string();
                Some((file_name, bytes))
            };
            import_document_images(
                store,
                data_dir,
                &body,
                load_zip,
                now_ms,
                &mut attachments_here,
            )
        };
        result.attachments += attachments_here;
        let created_ms = parse_frontmatter_ms(meta.get("created"), now_ms);
        let updated_ms = parse_frontmatter_ms(meta.get("updated"), now_ms);
        let title = unique_title(store, &title);
        let id = store.alloc_id();
        store.notes.push(Note {
            id,
            title,
            body,
            pinned,
            created_ms,
            updated_ms,
            group_id,
            order: 0,
            trashed_ms: None,
            trashed_by: None,
        });
        result.imported += 1;
        if result.first_note_id.is_none() {
            result.first_note_id = Some(id);
        }
    }
    result
}

pub fn slug(text: &str) -> String {
    let mut out = String::new();
    for ch in text.trim().chars() {
        if ch.is_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
        } else if (ch.is_whitespace() || matches!(ch, '-' | '_' | '—' | '/')) && !out.ends_with('-')
        {
            out.push('-');
        }
    }
    let trimmed = out.trim_matches('-').to_string();
    if trimmed.is_empty() {
        "untitled".to_string()
    } else {
        trimmed.chars().take(60).collect()
    }
}

fn unique_asset_name(used: &mut HashSet<String>, meta: &AttachmentMeta) -> String {
    let base = attachments::sanitize_name(&meta.name);
    if used.insert(base.clone()) {
        return base;
    }
    let short = &meta.id[..meta.id.len().min(8)];
    let candidate = format!("{short}-{base}");
    used.insert(candidate.clone());
    candidate
}

fn frontmatter(note: &Note, group: Option<&str>) -> String {
    let mut out = String::from("---\n");
    out.push_str(&format!("title: \"{}\"\n", note.title.replace('"', "'")));
    out.push_str(&format!("pinned: {}\n", note.pinned));
    if let Some(group) = group {
        out.push_str(&format!("group: \"{}\"\n", group.replace('"', "'")));
    }
    out.push_str(&format!("created: {}\n", note.created_ms));
    out.push_str(&format!("updated: {}\n", note.updated_ms));
    out.push_str("---\n\n");
    out
}

fn body_for_export(
    store: &Store,
    data_dir: Option<&Path>,
    note: &Note,
    asset_prefix: &str,
    assets: &mut Vec<(String, Vec<u8>)>,
    used_names: &mut HashSet<String>,
) -> String {
    rewrite_images(&note.body, |url| {
        let id = url.strip_prefix("sol-attachment://")?;
        let meta = store.attachments.get(id)?;
        let file_name = unique_asset_name(used_names, meta);
        if let Some(dir) = data_dir
            && let Ok(bytes) = attachments::read_bytes(dir, meta)
        {
            assets.push((format!("{asset_prefix}{file_name}"), bytes));
        }
        Some(format!("{asset_prefix}{file_name}"))
    })
}

pub fn export_note_bundle(
    store: &Store,
    data_dir: Option<&Path>,
    note: &Note,
) -> (String, Vec<(String, Vec<u8>)>) {
    let group = note
        .group_id
        .and_then(|id| store.page_group(id))
        .map(|g| g.name.clone());
    let mut assets = Vec::new();
    let mut used = HashSet::new();
    let body = body_for_export(store, data_dir, note, "assets/", &mut assets, &mut used);
    let md = format!("{}{}", frontmatter(note, group.as_deref()), body);
    (md, assets)
}

pub fn export_note_zip(store: &Store, data_dir: Option<&Path>, note: &Note) -> Vec<u8> {
    let (md, assets) = export_note_bundle(store, data_dir, note);
    let mut entries = vec![("page.md".to_string(), md.into_bytes())];
    entries.extend(assets);
    zip_write(&entries)
}

pub fn export_all_zip(store: &Store, data_dir: Option<&Path>, now_ms: i64) -> Vec<u8> {
    let mut entries: Vec<(String, Vec<u8>)> = Vec::new();
    let mut used_assets = HashSet::new();
    let mut folder_counts: HashMap<String, usize> = HashMap::new();
    for note in store.notes.iter().filter(|n| !n.is_trashed()) {
        let group_name = note
            .group_id
            .and_then(|id| store.page_group(id))
            .map(|g| g.name.clone());
        let folder = group_name.as_deref().map(slug);
        let prefix = folder
            .as_deref()
            .map(|f| format!("{f}/"))
            .unwrap_or_default();
        let asset_prefix = if folder.is_some() {
            "../assets/"
        } else {
            "assets/"
        };
        let mut assets = Vec::new();
        let body = body_for_export(
            store,
            data_dir,
            note,
            asset_prefix,
            &mut assets,
            &mut used_assets,
        );
        let md = format!("{}{}", frontmatter(note, group_name.as_deref()), body);
        let base_slug = slug(&note.title);
        let folder_key = folder.clone().unwrap_or_default();
        let count = folder_counts.entry(folder_key).or_insert(0);
        let file_name = if *count == 0 {
            format!("{base_slug}.md")
        } else {
            format!("{base_slug}-{}.md", *count + 1)
        };
        *count += 1;
        entries.push((format!("{prefix}{file_name}"), md.into_bytes()));
        for (path, bytes) in assets {
            let normalized = path.replace("../", "");
            let asset_name = normalized.strip_prefix("assets/").unwrap_or(&normalized);
            let full = format!("assets/{asset_name}");
            if !entries.iter().any(|(name, _)| name == &full) {
                entries.push((full, bytes));
            }
        }
    }
    let workspace = serde_json::json!({
        "version": 1,
        "exported_ms": now_ms,
        "schema": store.schema,
        "notes": store.notes.iter().filter(|n| !n.is_trashed()).count(),
        "groups": store.groups.iter().map(|g| g.name.clone()).collect::<Vec<_>>(),
    });
    entries.insert(
        0,
        (
            WORKSPACE_JSON.to_string(),
            serde_json::to_vec_pretty(&workspace).unwrap_or_default(),
        ),
    );
    zip_write(&entries)
}

// ----- stored ZIP writer/reader -----------------------------------------------------------

fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = 0xffff_ffffu32;
    for &byte in bytes {
        crc ^= byte as u32;
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xedb8_8320 & mask);
        }
    }
    !crc
}

fn push_u16(out: &mut Vec<u8>, value: u16) {
    out.extend_from_slice(&value.to_le_bytes());
}
fn push_u32(out: &mut Vec<u8>, value: u32) {
    out.extend_from_slice(&value.to_le_bytes());
}

pub fn zip_write(entries: &[(String, Vec<u8>)]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut central = Vec::new();
    let mut count = 0u16;
    for (name, data) in entries {
        let Some(safe) = safe_zip_path(name) else {
            continue;
        };
        let name_bytes = safe.as_bytes();
        let crc = crc32(data);
        let offset = out.len() as u32;
        push_u32(&mut out, 0x0403_4b50);
        push_u16(&mut out, 20);
        push_u16(&mut out, 0x0800);
        push_u16(&mut out, 0);
        push_u16(&mut out, 0);
        push_u16(&mut out, 0);
        push_u32(&mut out, crc);
        push_u32(&mut out, data.len() as u32);
        push_u32(&mut out, data.len() as u32);
        push_u16(&mut out, name_bytes.len() as u16);
        push_u16(&mut out, 0);
        out.extend_from_slice(name_bytes);
        out.extend_from_slice(data);
        push_u32(&mut central, 0x0201_4b50);
        push_u16(&mut central, 20);
        push_u16(&mut central, 20);
        push_u16(&mut central, 0x0800);
        push_u16(&mut central, 0);
        push_u16(&mut central, 0);
        push_u16(&mut central, 0);
        push_u32(&mut central, crc);
        push_u32(&mut central, data.len() as u32);
        push_u32(&mut central, data.len() as u32);
        push_u16(&mut central, name_bytes.len() as u16);
        push_u16(&mut central, 0);
        push_u16(&mut central, 0);
        push_u16(&mut central, 0);
        push_u16(&mut central, 0);
        push_u32(&mut central, 0);
        push_u32(&mut central, offset);
        central.extend_from_slice(name_bytes);
        count = count.saturating_add(1);
    }
    let central_offset = out.len() as u32;
    let central_size = central.len() as u32;
    out.extend_from_slice(&central);
    push_u32(&mut out, 0x0605_4b50);
    push_u16(&mut out, 0);
    push_u16(&mut out, 0);
    push_u16(&mut out, count);
    push_u16(&mut out, count);
    push_u32(&mut out, central_size);
    push_u32(&mut out, central_offset);
    push_u16(&mut out, 0);
    out
}

fn read_u16(bytes: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(bytes.get(at..at + 2)?.try_into().ok()?))
}
fn read_u32(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?))
}

pub fn zip_read(bytes: &[u8]) -> Result<Vec<(String, Vec<u8>)>, String> {
    if bytes.len() < 22 {
        return Err("Not a valid ZIP archive.".into());
    }
    let search_from = bytes.len().saturating_sub(22 + 65535);
    let mut eocd = None;
    for i in (search_from..=bytes.len() - 22).rev() {
        if read_u32(bytes, i) == Some(0x0605_4b50) {
            eocd = Some(i);
            break;
        }
    }
    let Some(eocd) = eocd else {
        return Err("Not a valid ZIP archive.".into());
    };
    let count = read_u16(bytes, eocd + 10).unwrap_or(0) as usize;
    let mut offset = read_u32(bytes, eocd + 16).ok_or("Invalid ZIP directory.")? as usize;
    let mut out = Vec::new();
    for _ in 0..count {
        if read_u32(bytes, offset) != Some(0x0201_4b50) {
            return Err("Invalid ZIP directory entry.".into());
        }
        let method = read_u16(bytes, offset + 10).ok_or("Invalid ZIP entry.")?;
        let compressed = read_u32(bytes, offset + 20).ok_or("Invalid ZIP entry.")? as usize;
        let uncompressed = read_u32(bytes, offset + 24).ok_or("Invalid ZIP entry.")? as usize;
        let name_len = read_u16(bytes, offset + 28).ok_or("Invalid ZIP entry.")? as usize;
        let extra_len = read_u16(bytes, offset + 30).ok_or("Invalid ZIP entry.")? as usize;
        let comment_len = read_u16(bytes, offset + 32).ok_or("Invalid ZIP entry.")? as usize;
        let local = read_u32(bytes, offset + 42).ok_or("Invalid ZIP entry.")? as usize;
        let name_start = offset + 46;
        let name_end = name_start + name_len;
        let name = String::from_utf8_lossy(
            bytes
                .get(name_start..name_end)
                .ok_or("Truncated ZIP name.")?,
        )
        .into_owned();
        offset = name_end + extra_len + comment_len;
        let Some(safe_name) = safe_zip_path(&name) else {
            continue;
        };
        if method != 0 {
            return Err(format!("Unsupported compressed ZIP entry: {safe_name}"));
        }
        if uncompressed != compressed {
            return Err("Invalid stored ZIP entry size.".into());
        }
        if read_u32(bytes, local) != Some(0x0403_4b50) {
            return Err("Invalid ZIP local header.".into());
        }
        let local_name_len = read_u16(bytes, local + 26).ok_or("Invalid ZIP header.")? as usize;
        let local_extra = read_u16(bytes, local + 28).ok_or("Invalid ZIP header.")? as usize;
        let data_start = local + 30 + local_name_len + local_extra;
        let data = bytes
            .get(data_start..data_start + compressed)
            .ok_or("Truncated ZIP entry.")?
            .to_vec();
        out.push((safe_name, data));
    }
    Ok(out)
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::attachments;
    use crate::model::{GroupKind, Store};

    static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

    fn temp_dir(tag: &str) -> PathBuf {
        let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("sol-xfer-{tag}-{}-{n}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn imports_frontmatter_images_groups_and_duplicate_titles() {
        let dir = temp_dir("import");
        std::fs::write(dir.join("shot.png"), b"fake png bytes").unwrap();
        let md = b"---\ntitle: \"Trip plan\"\npinned: true\ngroup: Travel\ncreated: 2026-01-02\nupdated: 1767330000000\n---\n\n## Day one\n\n![Beach](shot.png)\n\n- Pack\n";
        let mut store = Store::empty();
        let result = import_sources(
            &mut store,
            Some(&dir),
            5_000,
            vec![ImportSource {
                name: "trip.md".into(),
                base_dir: Some(dir.clone()),
                bytes: md.to_vec(),
            }],
        );
        assert_eq!(result.imported, 1);
        assert_eq!(result.attachments, 1);
        let note = &store.notes[0];
        assert_eq!(note.title, "Trip plan");
        assert!(note.pinned);
        let gid = note.group_id.unwrap();
        let saved_gid = gid;
        assert_eq!(store.page_group(gid).unwrap().name, "Travel");
        assert!(note.body.contains("## Day one"));
        let id_pos = note
            .body
            .find("sol-attachment://")
            .expect("rewritten image");
        let start = id_pos + "sol-attachment://".len();
        let end = note.body[start..].find(')').unwrap() + start;
        let att_id = &note.body[start..end];
        assert!(store.attachments.contains_key(att_id));
        assert_eq!(
            attachments::read_bytes(&dir, store.attachments.get(att_id).unwrap()).unwrap(),
            b"fake png bytes"
        );
        assert_eq!(result.first_note_id, Some(note.id));

        // Importing the same Markdown again gets a (imported) suffix instead of overwriting.
        let again = import_sources(
            &mut store,
            Some(&dir),
            6_000,
            vec![ImportSource {
                name: "trip.md".into(),
                base_dir: Some(dir.clone()),
                bytes: md.to_vec(),
            }],
        );
        assert_eq!(again.imported, 1);
        assert_eq!(store.notes[1].title, "Trip plan (imported)");
        assert_eq!(
            store.notes[1].group_id,
            Some(saved_gid),
            "existing group reused by name"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn markdown_without_frontmatter_uses_h1_or_filename_and_ignores_unknown() {
        let mut store = Store::empty();
        let result = import_sources(
            &mut store,
            None,
            1,
            vec![
                ImportSource {
                    name: "notes.md".into(),
                    base_dir: None,
                    bytes: b"# My Heading\nBody text".to_vec(),
                },
                ImportSource {
                    name: "Plain file.txt".into(),
                    base_dir: None,
                    bytes: b"just text".to_vec(),
                },
                ImportSource {
                    name: "ignored.bin".into(),
                    base_dir: None,
                    bytes: vec![0, 1, 2],
                },
            ],
        );
        assert_eq!(result.imported, 2);
        assert_eq!(result.skipped, 1);
        assert_eq!(store.notes[0].title, "My Heading");
        assert_eq!(store.notes[0].body, "# My Heading\nBody text");
        assert_eq!(store.notes[1].title, "Plain file");
        assert_eq!(store.notes[0].group_id, None);
    }

    #[test]
    fn zip_roundtrip_skips_unsafe_paths_and_blocks_traversal() {
        let entries = vec![
            ("page.md".to_string(), b"hello".to_vec()),
            ("/absolute.txt".to_string(), b"no".to_vec()),
            ("../evil.txt".to_string(), b"no".to_vec()),
            ("assets/pic.png".to_string(), vec![1, 2, 3]),
        ];
        let zip = zip_write(&entries);
        let read = zip_read(&zip).unwrap();
        assert_eq!(read.len(), 2);
        assert_eq!(read[0], ("page.md".to_string(), b"hello".to_vec()));
        assert_eq!(read[1], ("assets/pic.png".to_string(), vec![1, 2, 3]));

        // Tamper a stored name in the local + central headers into a traversal path of equal length.
        let mut bad = zip_write(&[("path.txt".to_string(), b"x".to_vec())]);
        let needle = b"path.txt";
        let replacement = b"../x.txt";
        let mut replaced = 0;
        let mut i = 0;
        while i + needle.len() <= bad.len() {
            if &bad[i..i + needle.len()] == needle {
                bad[i..i + needle.len()].copy_from_slice(replacement);
                replaced += 1;
                i += needle.len();
            } else {
                i += 1;
            }
        }
        assert_eq!(replaced, 2, "local and central names patched");
        let read = zip_read(&bad).unwrap();
        assert!(read.is_empty(), "path traversal entry skipped");
    }

    #[test]
    fn exports_page_bundle_and_all_zip_with_assets_and_workspace_json() {
        let dir = temp_dir("export");
        let mut store = Store::empty();
        let gid = store.add_group(GroupKind::Pages, 10, "Work");
        let meta = attachments::ingest(
            &mut store,
            Some(&dir),
            "photo.png",
            "image/png",
            b"png-bytes",
            10,
        )
        .unwrap();
        let id = store.add_note(
            20,
            "My Page",
            format!("Intro\n\n![pic](sol-attachment://{})\n", meta.id),
        );
        let note = store.note_mut(id).unwrap();
        note.group_id = Some(gid);
        note.pinned = true;

        let (md, assets) = export_note_bundle(&store, Some(&dir), store.note(id).unwrap());
        assert!(md.starts_with("---\ntitle: \"My Page\"\npinned: true\ngroup: \"Work\"\n"));
        assert!(md.contains("![pic](assets/photo.png)"));
        assert_eq!(assets.len(), 1);
        assert_eq!(assets[0].0, "assets/photo.png");
        assert_eq!(assets[0].1, b"png-bytes");

        let zip = export_note_zip(&store, Some(&dir), store.note(id).unwrap());
        let files: HashMap<String, Vec<u8>> = zip_read(&zip).unwrap().into_iter().collect();
        assert!(files.contains_key("page.md"));
        assert_eq!(files.get("assets/photo.png").unwrap(), b"png-bytes");

        let all = export_all_zip(&store, Some(&dir), 123);
        let files: HashMap<String, Vec<u8>> = zip_read(&all).unwrap().into_iter().collect();
        assert!(files.contains_key("workspace.json"));
        let workspace: serde_json::Value =
            serde_json::from_slice(&files["workspace.json"]).unwrap();
        assert_eq!(workspace["notes"], 1);
        assert_eq!(workspace["groups"][0], "Work");
        let page_md = String::from_utf8(files["work/my-page.md"].clone()).unwrap();
        assert!(page_md.contains("![pic](../assets/photo.png)"));
        assert_eq!(files.get("assets/photo.png").unwrap(), b"png-bytes");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn imports_exported_zip_with_assets() {
        let dir = temp_dir("zipimport");
        let mut store = Store::empty();
        let meta = attachments::ingest(
            &mut store,
            Some(&dir),
            "pic.png",
            "image/png",
            b"image-bytes",
            1,
        )
        .unwrap();
        let id = store.add_note(2, "Bundle", format!("![x](sol-attachment://{})\n", meta.id));
        let folder = store.add_page_group(3, "Folder");
        store.move_note_to_group(id, Some(folder));
        let zip = export_all_zip(&store, Some(&dir), 4);

        let mut fresh = Store::empty();
        let result = import_sources(
            &mut fresh,
            Some(&dir),
            5,
            vec![ImportSource {
                name: "sol-export.zip".into(),
                base_dir: None,
                bytes: zip,
            }],
        );
        assert_eq!(result.imported, 1);
        assert_eq!(result.attachments, 1);
        assert_eq!(fresh.notes[0].title, "Bundle");
        assert!(fresh.notes[0].body.contains("sol-attachment://"));
        assert!(fresh.notes[0].group_id.is_some());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
