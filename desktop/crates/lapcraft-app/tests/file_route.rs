use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

use lapcraft_app::{FileRoute, classify_path, classify_urls};

static COUNTER: AtomicU32 = AtomicU32::new(0);

fn temp_dir(name: &str) -> PathBuf {
    let id = COUNTER.fetch_add(1, Ordering::SeqCst);
    let path =
        std::env::temp_dir().join(format!("lapcraft-route-{name}-{}-{id}", std::process::id()));
    let _ = fs::remove_dir_all(&path);
    fs::create_dir_all(&path).unwrap();
    path
}

fn touch(path: &Path) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    fs::write(path, b"fixture").unwrap();
}

#[test]
fn file_route_classifies_archives_and_videos_by_extension_case_insensitively() {
    let root = temp_dir("extensions");
    let lower_zip = root.join("backup.zip");
    let upper_zip = root.join("BACKUP.ZIP");
    let mp4 = root.join("clip.mp4");
    let mov = root.join("clip.MOV");
    let m4v = root.join("clip.m4v");
    for path in [&lower_zip, &upper_zip, &mp4, &mov, &m4v] {
        touch(path);
    }

    assert_eq!(classify_path(&lower_zip), FileRoute::Archive(lower_zip));
    assert_eq!(classify_path(&upper_zip), FileRoute::Archive(upper_zip));
    assert_eq!(classify_path(&mp4), FileRoute::ReplayVideo(mp4));
    assert_eq!(classify_path(&mov), FileRoute::ReplayVideo(mov));
    assert_eq!(classify_path(&m4v), FileRoute::ReplayVideo(m4v));
}

#[test]
fn file_route_requires_existing_files_and_keeps_extension_classification() {
    let root = temp_dir("files");
    let missing = root.join("missing.zip");
    let directory = root.join("folder.zip");
    fs::create_dir_all(&directory).unwrap();
    let misleading_archive = root.join("backup.txt");
    let misleading_text = root.join("archive.zip");
    fs::write(&misleading_archive, b"PK\x03\x04not-really-text").unwrap();
    fs::write(&misleading_text, b"not a zip").unwrap();
    let supported_archive = root.join("readable.ZIP");

    assert_eq!(classify_path(&missing), FileRoute::Missing(missing.clone()));
    assert_eq!(
        classify_path(&directory),
        FileRoute::Unsupported(directory.clone())
    );
    assert_eq!(
        classify_path(&misleading_archive),
        FileRoute::Unsupported(misleading_archive.clone())
    );
    assert_eq!(
        classify_path(&misleading_text),
        FileRoute::Archive(misleading_text.clone())
    );
    assert_eq!(
        classify_path(&root.join("missing.mp4")),
        FileRoute::Missing(root.join("missing.mp4"))
    );
    assert_eq!(
        classify_path(&supported_archive),
        FileRoute::Missing(supported_archive.clone())
    );
    touch(&supported_archive);
    assert_eq!(
        classify_path(&supported_archive),
        FileRoute::Archive(supported_archive.clone())
    );
}

#[test]
fn file_route_decodes_file_urls_percent_encoding_and_ignores_other_urls() {
    let root = temp_dir("urls");
    let spaced_dir = root.join("with space");
    let archive = spaced_dir.join("my backup.zip");
    let missing = spaced_dir.join("missing.mp4");
    let unsupported = spaced_dir.join("notes.txt");
    touch(&archive);
    touch(&unsupported);
    let archive_url = format!(
        "file://{}",
        archive.display().to_string().replace(' ', "%20")
    );
    let missing_url = format!(
        "file://localhost{}",
        missing.display().to_string().replace(' ', "%20")
    );
    let unsupported_url = format!(
        "file://{}",
        unsupported.display().to_string().replace(' ', "%20")
    );
    let urls = vec![
        "https://example.com/backup.zip".to_owned(),
        archive_url,
        "mailto:driver@example.com".to_owned(),
        missing_url.clone(),
        unsupported_url.clone(),
    ];

    assert_eq!(
        classify_urls(&urls),
        vec![
            FileRoute::Archive(archive),
            FileRoute::Missing(missing),
            FileRoute::Unsupported(unsupported),
        ]
    );
}

#[test]
fn file_route_malformed_and_non_local_file_urls_are_ignored() {
    let urls = vec![
        "file://remote-host/tmp/backup.zip".to_owned(),
        "file:///tmp/bad%2.zip".to_owned(),
        "file://".to_owned(),
        "https://example.com/clip.mp4".to_owned(),
    ];
    assert!(classify_urls(&urls).is_empty());
}
