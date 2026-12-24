use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{mpsc, Arc};

use ignore::{WalkBuilder, WalkState};
use nucleo_matcher::pattern::{CaseMatching, Normalization, Pattern};
use nucleo_matcher::{Config, Matcher, Utf32Str};

use crate::model::{CoreError, SearchHit};

const DEFAULT_MAX_DEPTH: usize = 8;
const MAX_SCANNED_ENTRIES: usize = 60_000;

pub fn fuzzy_search(
    root: &Path,
    query: &str,
    include_hidden: bool,
    limit: usize,
) -> Result<Vec<SearchHit>, CoreError> {
    if !root.exists() {
        return Err(CoreError::NotFound(root.display().to_string()));
    }

    let trimmed = query.trim();
    if trimmed.is_empty() || limit == 0 {
        return Ok(Vec::new());
    }

    let threads = std::thread::available_parallelism()
        .map(|n| n.get().clamp(1, 4))
        .unwrap_or(2);

    let (tx, rx) = mpsc::channel::<(PathBuf, bool)>();
    let scanned = Arc::new(AtomicUsize::new(0));

    WalkBuilder::new(root)
        .hidden(!include_hidden)
        .max_depth(Some(DEFAULT_MAX_DEPTH))
        .threads(threads)
        .build_parallel()
        .run(|| {
            let tx = tx.clone();
            let scanned = Arc::clone(&scanned);
            Box::new(move |entry| {
                let Ok(entry) = entry else {
                    return WalkState::Continue;
                };
                if entry.depth() == 0 {
                    return WalkState::Continue;
                }
                if scanned.fetch_add(1, Ordering::Relaxed) >= MAX_SCANNED_ENTRIES {
                    return WalkState::Quit;
                }
                let is_dir = entry.file_type().is_some_and(|ft| ft.is_dir());
                let _ = tx.send((entry.into_path(), is_dir));
                WalkState::Continue
            })
        });

    drop(tx);

    let mut matcher = Matcher::new(Config::DEFAULT.match_paths());
    let pattern = Pattern::parse(trimmed, CaseMatching::Ignore, Normalization::Smart);
    let mut utf32_buf = Vec::new();
    let mut hits = Vec::new();

    for (path, is_dir) in rx {
        let rel = path.strip_prefix(root).unwrap_or(&path);
        let rel_str = rel.to_string_lossy();
        utf32_buf.clear();

        if let Some(score) = pattern.score(Utf32Str::new(&rel_str, &mut utf32_buf), &mut matcher) {
            let name = path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| rel_str.clone().into_owned());

            hits.push(SearchHit {
                name,
                relative_path: rel_str.into_owned(),
                full_path: path.to_string_lossy().into_owned(),
                is_dir,
                score,
            });
        }
    }

    hits.sort_by(|a, b| {
        b.score
            .cmp(&a.score)
            .then_with(|| a.relative_path.len().cmp(&b.relative_path.len()))
            .then_with(|| a.relative_path.cmp(&b.relative_path))
    });
    hits.truncate(limit);

    Ok(hits)
}
