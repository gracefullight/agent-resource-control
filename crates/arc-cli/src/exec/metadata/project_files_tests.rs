//! Capture, reuse and invalidation of a Makefile entry. No tool is started.
use super::*;
use std::fs;

struct Dirs(PathBuf);
impl Drop for Dirs {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn makefile_entry_is_captured_reused_refreshed_and_invalidated() {
    // Beside the test binary: neither /tmp nor TMPDIR.
    let root = std::env::current_exe()
        .unwrap()
        .with_file_name(format!("arc-project-files-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let dirs = Dirs(root.clone());
    let (cache, project) = (root.join("cache"), root.join("project"));
    fs::create_dir_all(&project).unwrap();
    let store = || store::Store::at(cache.clone());
    let make = ProjectFileKind::Makefile;
    let capture = || capture_in(store(), make, &project);

    // Nothing to select: no file, no entry.
    let empty = capture();
    assert!(empty.files.is_empty() && empty.unchanged(make));
    assert_eq!(empty.cache, Outcome::Miss);

    fs::write(project.join("Makefile"), "test:\n\tcargo test\n").unwrap();
    let first = capture();
    assert_eq!(first.cache, Outcome::Miss);
    // A case-insensitive file system may select it through `makefile`.
    assert!(first.files[0].name.eq_ignore_ascii_case("Makefile"));
    assert_eq!(first.files[0].contents, "test:\n\tcargo test\n");
    assert!(first.unchanged(make));
    // The entry records identity and digest, never the contents.
    let entries: Vec<_> = fs::read_dir(&cache)
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect();
    assert_eq!(entries.len(), 1);
    let text = fs::read_to_string(&entries[0]).unwrap();
    assert!(
        !text.contains("cargo test") && text.contains("\"ino\""),
        "{text}"
    );
    assert_eq!(capture().cache, Outcome::Hit);

    // Identical bytes in a new inode refresh the identity and stay a hit.
    let replaced = project.join("Makefile.new");
    fs::write(&replaced, "test:\n\tcargo test\n").unwrap();
    fs::rename(&replaced, project.join("Makefile")).unwrap();
    assert!(
        !first.unchanged(make),
        "the decision boundary sees the new inode"
    );
    let refreshed = capture();
    assert_eq!(refreshed.cache, Outcome::Hit);
    assert_eq!(capture().cache, Outcome::Hit);

    // Edited contents are a miss with the new bytes.
    fs::write(project.join("Makefile"), "test:\n\tgo test ./...\n").unwrap();
    assert!(!refreshed.unchanged(make));
    let edited = capture();
    assert_eq!(edited.cache, Outcome::Miss);
    assert_eq!(edited.files[0].contents, "test:\n\tgo test ./...\n");
    assert_eq!(capture().cache, Outcome::Hit);

    // A created higher-precedence file is selected instead: a miss.
    fs::write(project.join("GNUmakefile"), "all:\n\tcargo build\n").unwrap();
    let preferred = capture();
    assert_eq!(preferred.cache, Outcome::Miss);
    assert_eq!(preferred.files[0].name, "GNUmakefile");

    // An oversized or non-UTF-8 file is not captured.
    fs::write(
        project.join("GNUmakefile"),
        vec![b'a'; MAX_PROJECT_FILE_BYTES + 1],
    )
    .unwrap();
    assert!(capture().files.is_empty());
    fs::write(project.join("GNUmakefile"), [0xff, 0xfe]).unwrap();
    assert!(capture().files.is_empty());

    // Without a usable cache location the file is still read, never kept.
    fs::remove_file(project.join("GNUmakefile")).unwrap();
    let uncached = capture_in(None, make, &project);
    assert_eq!(uncached.cache, Outcome::None);
    assert_eq!(uncached.files.len(), 1);
    // Other kinds select their own names.
    fs::write(project.join(".justfile"), "build:\n\tcargo build\n").unwrap();
    let just = capture_in(None, ProjectFileKind::Justfile, &project);
    assert_eq!(just.files[0].name, ".justfile");
    assert_eq!(
        kind(&["task".into(), "build".into()]),
        Some(ProjectFileKind::Taskfile)
    );
    assert_eq!(kind(&["cargo".into()]), None);
    drop(dirs);
    assert!(!root.exists());
}
