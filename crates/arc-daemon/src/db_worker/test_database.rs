//! Unit and worker-runtime tests only: a fresh fixture database that starts
//! as a byte copy of one database this process created through
//! `arc_storage::open_and_migrate`, then opens through that same production
//! path, which assesses and verifies the copied history before returning.
//! Each worker fixture then skips re-running every migration (about 30 ms of
//! DDL each, hundreds of times per binary). An existing file (a reopen or
//! upgrade fixture) is opened as it is; the storage crate's migration tests
//! keep migrating their own fresh files.
use rusqlite::Connection;
use std::{fs, io, io::Write, path::Path, sync::OnceLock};

pub(crate) fn migrated(path: &Path) -> Connection {
    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        fs::create_dir_all(parent).unwrap();
    }
    match fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
    {
        Ok(mut file) => file.write_all(template()).unwrap(),
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
        Err(error) => panic!("cannot create {}: {error}", path.display()),
    }
    arc_storage::open_and_migrate(path).unwrap()
}

/// The bytes of a database migrated once by `arc_storage::open_and_migrate`,
/// checkpointed and closed so the main file holds every page.
fn template() -> &'static [u8] {
    static TEMPLATE: OnceLock<Vec<u8>> = OnceLock::new();
    TEMPLATE.get_or_init(|| {
        let dir = arc_core::runtime_root().unwrap().join(format!(
            "worker-template-{}",
            arc_core::process_identity::random_job_id().unwrap()
        ));
        let path = dir.join("template.sqlite3");
        let connection = arc_storage::open_and_migrate(&path).unwrap();
        let busy: i64 = connection
            .query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |row| row.get(0))
            .unwrap();
        assert_eq!(busy, 0, "template checkpoint was blocked");
        connection.close().map_err(|(_, error)| error).unwrap();
        assert!(!dir.join("template.sqlite3-wal").exists());
        let bytes = fs::read(&path).unwrap();
        fs::remove_dir_all(&dir).unwrap();
        bytes
    })
}
