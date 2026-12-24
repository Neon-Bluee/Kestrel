use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use notify::{Event, RecommendedWatcher, RecursiveMode, Watcher};

use crate::model::CoreError;

const DEBOUNCE_WINDOW: Duration = Duration::from_millis(180);

pub struct DirectoryWatcher {
    watcher: RecommendedWatcher,
    current_path: Option<PathBuf>,
}

impl DirectoryWatcher {
    pub fn new<F>(on_change: F) -> Result<Self, CoreError>
    where
        F: Fn(String) + Send + 'static,
    {
        let initial = Instant::now()
            .checked_sub(DEBOUNCE_WINDOW)
            .unwrap_or_else(Instant::now);
        let last_emit = Arc::new(Mutex::new(initial));

        let watcher = notify::recommended_watcher(move |res: notify::Result<Event>| {
            let Ok(event) = res else { return };
            if event.paths.is_empty() {
                return;
            }
            let Ok(mut guard) = last_emit.lock() else {
                return;
            };
            let now = Instant::now();
            if now.duration_since(*guard) < DEBOUNCE_WINDOW {
                return;
            }
            *guard = now;

            if let Some(first) = event.paths.first() {
                let target = first.parent().unwrap_or(first);
                on_change(target.to_string_lossy().into_owned());
            }
        })?;

        Ok(Self {
            watcher,
            current_path: None,
        })
    }

    pub fn watch(&mut self, dir: &Path) -> Result<(), CoreError> {
        if let Some(ref prev) = self.current_path {
            if prev == dir {
                return Ok(());
            }
            let _ = self.watcher.unwatch(prev);
        }

        self.watcher.watch(dir, RecursiveMode::NonRecursive)?;
        self.current_path = Some(dir.to_path_buf());
        Ok(())
    }
}
