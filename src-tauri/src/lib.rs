use std::path::PathBuf;
use std::sync::Mutex;

use kestrel_core::{
    create_folder, default_places, fuzzy_search, list_directory, load_preview, rename_entry,
    DirectoryListing, DirectoryWatcher, PreviewPayload, QuickPlace, SearchHit, SortField,
    SortOrder,
};
use tauri::{AppHandle, Emitter, State};

struct AppState {
    watcher: Mutex<Option<DirectoryWatcher>>,
}

#[tauri::command]
fn get_places() -> Vec<QuickPlace> {
    default_places()
}

#[tauri::command]
async fn list_dir(
    path: String,
    show_hidden: bool,
    sort_by: SortField,
    sort_order: SortOrder,
) -> Result<DirectoryListing, String> {
    tauri::async_runtime::spawn_blocking(move || {
        list_directory(&PathBuf::from(path), show_hidden, sort_by, sort_order)
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn search_files(
    root: String,
    query: String,
    include_hidden: bool,
    limit: usize,
) -> Result<Vec<SearchHit>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        fuzzy_search(&PathBuf::from(root), &query, include_hidden, limit)
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn preview_file(path: String) -> Result<PreviewPayload, String> {
    tauri::async_runtime::spawn_blocking(move || {
        load_preview(&PathBuf::from(path)).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn open_item(path: String) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || open::that(path).map_err(|e| e.to_string()))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn make_folder(parent: String, name: String) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        create_folder(&PathBuf::from(parent), &name)
            .map(|p| p.to_string_lossy().into_owned())
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn rename_item(path: String, new_name: String) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        rename_entry(&PathBuf::from(path), &new_name)
            .map(|p| p.to_string_lossy().into_owned())
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
fn watch_dir(path: String, app: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    let mut guard = state
        .watcher
        .lock()
        .map_err(|_| "watcher state poisoned".to_string())?;

    if guard.is_none() {
        let handle = app.clone();
        let watcher = DirectoryWatcher::new(move |changed_dir| {
            let _ = handle.emit("fs-changed", changed_dir);
        })
        .map_err(|e| e.to_string())?;
        *guard = Some(watcher);
    }

    if let Some(watcher) = guard.as_mut() {
        watcher
            .watch(&PathBuf::from(path))
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .manage(AppState {
            watcher: Mutex::new(None),
        })
        .invoke_handler(tauri::generate_handler![
            get_places,
            list_dir,
            search_files,
            preview_file,
            open_item,
            make_folder,
            rename_item,
            watch_dir
        ])
        .run(tauri::generate_context!())
        .expect("failed to launch Kestrel");
}
