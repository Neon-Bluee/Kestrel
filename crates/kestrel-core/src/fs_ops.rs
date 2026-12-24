use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use crate::model::{
    CoreError, DirectoryListing, EntryKind, FileEntry, PreviewPayload, QuickPlace, SortField,
    SortOrder,
};

const MAX_TEXT_PREVIEW_BYTES: u64 = 128 * 1024;

pub fn default_places() -> Vec<QuickPlace> {
    let mut places = Vec::new();
    let candidates = [
        ("Home", dirs::home_dir()),
        ("Desktop", dirs::desktop_dir()),
        ("Documents", dirs::document_dir()),
        ("Downloads", dirs::download_dir()),
    ];

    for (label, maybe_path) in candidates {
        if let Some(p) = maybe_path {
            if p.exists() {
                places.push(QuickPlace {
                    label: label.to_string(),
                    path: p.to_string_lossy().into_owned(),
                });
            }
        }
    }

    #[cfg(unix)]
    places.push(QuickPlace {
        label: "Root".to_string(),
        path: "/".to_string(),
    });

    #[cfg(windows)]
    places.push(QuickPlace {
        label: "C:\\".to_string(),
        path: "C:\\".to_string(),
    });

    places
}

pub fn list_directory(
    dir: &Path,
    show_hidden: bool,
    sort_by: SortField,
    sort_order: SortOrder,
) -> Result<DirectoryListing, CoreError> {
    if !dir.exists() {
        return Err(CoreError::NotFound(dir.display().to_string()));
    }
    if !dir.is_dir() {
        return Err(CoreError::NotDirectory(dir.display().to_string()));
    }

    let raw_canonical = fs::canonicalize(dir).unwrap_or_else(|_| dir.to_path_buf());
    #[cfg(windows)]
    let canonical = {
        let s = raw_canonical.to_string_lossy();
        PathBuf::from(s.strip_prefix(r"\\?\").unwrap_or(&s))
    };
    #[cfg(not(windows))]
    let canonical = raw_canonical;
    let parent = canonical
        .parent()
        .map(|p| p.to_string_lossy().into_owned());

    let mut entries = Vec::new();
    for item in fs::read_dir(&canonical)? {
        let Ok(entry) = item else { continue };
        let name = entry.file_name().to_string_lossy().into_owned();
        let is_hidden = name.starts_with('.');
        if is_hidden && !show_hidden {
            continue;
        }

        let path = entry.path();
        let sym_meta = fs::symlink_metadata(&path);
        let target_meta = fs::metadata(&path);

        let kind = match (&sym_meta, &target_meta) {
            (Ok(sm), _) if sm.file_type().is_symlink() => EntryKind::Symlink,
            (_, Ok(tm)) if tm.is_dir() => EntryKind::Dir,
            _ => EntryKind::File,
        };

        let meta = target_meta.or(sym_meta).ok();
        let size = meta
            .as_ref()
            .filter(|m| m.is_file())
            .map_or(0, std::fs::Metadata::len);
        let modified_ms = meta
            .as_ref()
            .and_then(|m| m.modified().ok())
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .and_then(|d| u64::try_from(d.as_millis()).ok());

        let extension = if kind == EntryKind::File {
            path.extension()
                .map(|e| e.to_string_lossy().to_lowercase())
        } else {
            None
        };

        entries.push(FileEntry {
            name,
            path: path.to_string_lossy().into_owned(),
            kind,
            size,
            modified_ms,
            extension,
            is_hidden,
        });
    }

    sort_entries(&mut entries, sort_by, sort_order);

    Ok(DirectoryListing {
        path: canonical.to_string_lossy().into_owned(),
        parent,
        entries,
    })
}

fn sort_entries(entries: &mut [FileEntry], field: SortField, order: SortOrder) {
    entries.sort_by(|a, b| {
        let a_is_dir = matches!(a.kind, EntryKind::Dir);
        let b_is_dir = matches!(b.kind, EntryKind::Dir);

        let group_ord = b_is_dir.cmp(&a_is_dir);
        if group_ord != std::cmp::Ordering::Equal {
            return group_ord;
        }

        let cmp = match field {
            SortField::Name => a.name.to_lowercase().cmp(&b.name.to_lowercase()),
            SortField::Size => a.size.cmp(&b.size),
            SortField::Modified => a.modified_ms.cmp(&b.modified_ms),
            SortField::Extension => a.extension.cmp(&b.extension),
        };

        let ordered = match order {
            SortOrder::Asc => cmp,
            SortOrder::Desc => cmp.reverse(),
        };

        ordered.then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
}

pub fn load_preview(path: &Path) -> Result<PreviewPayload, CoreError> {
    if !path.exists() {
        return Err(CoreError::NotFound(path.display().to_string()));
    }

    if path.is_dir() {
        let item_count = fs::read_dir(path).map(|it| it.count()).unwrap_or(0);
        return Ok(PreviewPayload::Directory { item_count });
    }

    let meta = fs::metadata(path)?;
    let size = meta.len();
    let ext = path
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase());

    if let Some(ref e) = ext {
        if matches!(
            e.as_str(),
            "png" | "jpg" | "jpeg" | "gif" | "webp" | "svg" | "bmp" | "ico" | "avif"
        ) {
            return Ok(PreviewPayload::Image {
                path: path.to_string_lossy().into_owned(),
                size,
                extension: e.clone(),
            });
        }
        if e == "pdf" {
            return Ok(PreviewPayload::Pdf {
                path: path.to_string_lossy().into_owned(),
                size,
            });
        }
    }

    let file = File::open(path)?;
    let mut buf = Vec::with_capacity(size.min(MAX_TEXT_PREVIEW_BYTES) as usize);
    file.take(MAX_TEXT_PREVIEW_BYTES).read_to_end(&mut buf)?;

    if buf.contains(&0) {
        return Ok(PreviewPayload::Binary {
            size,
            extension: ext,
        });
    }

    let truncated = size > MAX_TEXT_PREVIEW_BYTES;
    let content = match String::from_utf8(buf) {
        Ok(text) => text,
        Err(err) => {
            let valid_up_to = err.utf8_error().valid_up_to();
            let bytes = err.into_bytes();
            if truncated && bytes.len().saturating_sub(valid_up_to) <= 4 {
                String::from_utf8_lossy(&bytes[..valid_up_to]).into_owned()
            } else {
                return Ok(PreviewPayload::Binary {
                    size,
                    extension: ext,
                });
            }
        }
    };

    let language = detect_language(ext.as_deref());
    Ok(PreviewPayload::Text {
        content,
        truncated,
        size,
        language,
    })
}

fn detect_language(ext: Option<&str>) -> String {
    match ext {
        Some("rs") => "Rust",
        Some("ts" | "tsx") => "TypeScript",
        Some("js" | "jsx" | "mjs") => "JavaScript",
        Some("py") => "Python",
        Some("c" | "h") => "C",
        Some("cpp" | "cc" | "hpp") => "C++",
        Some("toml") => "TOML",
        Some("json") => "JSON",
        Some("md" | "markdown") => "Markdown",
        Some("html" | "htm") => "HTML",
        Some("css") => "CSS",
        Some("sh" | "zsh" | "bash") => "Shell",
        Some("yaml" | "yml") => "YAML",
        Some("sql") => "SQL",
        _ => "Plain Text",
    }
    .to_string()
}

pub fn create_folder(parent: &Path, name: &str) -> Result<PathBuf, CoreError> {
    validate_single_segment(name)?;
    let target = parent.join(name);
    fs::create_dir(&target)?;
    Ok(target)
}

pub fn rename_entry(path: &Path, new_name: &str) -> Result<PathBuf, CoreError> {
    validate_single_segment(new_name)?;
    let parent = path
        .parent()
        .ok_or_else(|| CoreError::InvalidName("cannot rename root path".to_string()))?;
    let target = parent.join(new_name);
    fs::rename(path, &target)?;
    Ok(target)
}

fn validate_single_segment(name: &str) -> Result<(), CoreError> {
    let trimmed = name.trim();
    if trimmed.is_empty()
        || trimmed == "."
        || trimmed == ".."
        || trimmed.contains('/')
        || trimmed.contains('\\')
    {
        return Err(CoreError::InvalidName(name.to_string()));
    }
    Ok(())
}
