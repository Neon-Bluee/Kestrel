pub mod fs_ops;
pub mod model;
pub mod search;
pub mod watcher;

pub use fs_ops::{create_folder, default_places, list_directory, load_preview, rename_entry};
pub use model::{
    CoreError, DirectoryListing, EntryKind, FileEntry, PreviewPayload, QuickPlace, SearchHit,
    SortField, SortOrder,
};
pub use search::fuzzy_search;
pub use watcher::DirectoryWatcher;

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::sync::mpsc;
    use std::time::Duration;
    use tempfile::tempdir;

    #[test]
    fn lists_directories_before_files_and_filters_hidden() {
        let dir = tempdir().unwrap();
        fs::create_dir(dir.path().join("z_folder")).unwrap();
        fs::write(dir.path().join("a_file.txt"), "hello").unwrap();
        fs::write(dir.path().join(".secret"), "hidden").unwrap();

        let visible = list_directory(dir.path(), false, SortField::Name, SortOrder::Asc).unwrap();
        assert_eq!(visible.entries.len(), 2);
        assert_eq!(visible.entries[0].name, "z_folder");
        assert_eq!(visible.entries[0].kind, EntryKind::Dir);
        assert_eq!(visible.entries[1].name, "a_file.txt");

        let with_hidden =
            list_directory(dir.path(), true, SortField::Name, SortOrder::Asc).unwrap();
        assert_eq!(with_hidden.entries.len(), 3);
    }

    #[test]
    fn fuzzy_search_ranks_best_match_first() {
        let dir = tempdir().unwrap();
        fs::create_dir_all(dir.path().join("src/engine")).unwrap();
        fs::write(dir.path().join("src/engine/fuzzy_matcher.rs"), "fn main() {}").unwrap();
        fs::write(dir.path().join("src/unrelated.txt"), "text").unwrap();

        let hits = fuzzy_search(dir.path(), "fzmtch", false, 10).unwrap();
        assert!(!hits.is_empty());
        assert_eq!(hits[0].name, "fuzzy_matcher.rs");
    }

    #[test]
    fn preview_detects_text_image_pdf_and_binary() {
        let dir = tempdir().unwrap();

        let rs_file = dir.path().join("main.rs");
        fs::write(&rs_file, "fn main() { println!(\"hi\"); }").unwrap();
        match load_preview(&rs_file).unwrap() {
            PreviewPayload::Text { language, .. } => assert_eq!(language, "Rust"),
            other => panic!("expected Text preview, got {other:?}"),
        }

        let img = dir.path().join("photo.png");
        fs::write(&img, [0x89, b'P', b'N', b'G']).unwrap();
        assert!(matches!(load_preview(&img).unwrap(), PreviewPayload::Image { .. }));

        let pdf = dir.path().join("spec.pdf");
        fs::write(&pdf, b"%PDF-1.7").unwrap();
        assert!(matches!(load_preview(&pdf).unwrap(), PreviewPayload::Pdf { .. }));

        let bin = dir.path().join("blob.bin");
        fs::write(&bin, [0, 1, 2, 255]).unwrap();
        assert!(matches!(load_preview(&bin).unwrap(), PreviewPayload::Binary { .. }));
    }

    #[test]
    fn create_and_rename_rejects_traversal() {
        let dir = tempdir().unwrap();
        assert!(create_folder(dir.path(), "../escape").is_err());

        let created = create_folder(dir.path(), "drafts").unwrap();
        assert!(created.is_dir());

        let renamed = rename_entry(&created, "published").unwrap();
        assert!(renamed.is_dir());
        assert!(!created.exists());
    }

    #[test]
    fn watcher_emits_on_file_creation() {
        let dir = tempdir().unwrap();
        let (tx, rx) = mpsc::channel();
        let mut watcher = DirectoryWatcher::new(move |changed| {
            let _ = tx.send(changed);
        })
        .unwrap();

        watcher.watch(dir.path()).unwrap();
        std::thread::sleep(Duration::from_millis(150));
        fs::write(dir.path().join("ping.txt"), "1").unwrap();

        let received = rx.recv_timeout(Duration::from_secs(3));
        assert!(received.is_ok(), "expected live filesystem event");
    }
}
