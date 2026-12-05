use super::*;

struct Dir(PathBuf);
impl Dir {
    fn new(label: &str) -> Self {
        let path = PathBuf::from("/tmp").join(format!(
            "arc-journal-{label}-{}",
            arc_core::process_identity::random_job_id().unwrap()
        ));
        fs::create_dir(&path).unwrap();
        Self(path)
    }
    fn names(&self) -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(&self.0)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }
}
impl Drop for Dir {
    fn drop(&mut self) {
        if !std::thread::panicking() {
            fs::remove_dir_all(&self.0).unwrap();
        }
    }
}

#[test]
fn success_without_a_signal_keeps_every_write() {
    let dir = Dir::new("success");
    let path = dir.0.join("settings.json");
    fs::write(&path, b"old").unwrap();
    let mut journal = Journal::begin(".arc-test-");
    fs::write(&path, b"new").unwrap();
    journal
        .record(&path, Some(b"old".to_vec()), Some(b"new"))
        .unwrap();
    journal.finish(Ok(())).unwrap();
    assert_eq!(fs::read(&path).unwrap(), b"new");
}

#[test]
fn failure_restores_replaced_created_removed_and_in_place_files() {
    let dir = Dir::new("failure");
    let replaced = dir.0.join("settings.json");
    let created = dir.0.join("settings.json.arc-test-id");
    let removed = dir.0.join("removed");
    let owner = dir.0.join(".lock");
    fs::write(&replaced, b"previous settings").unwrap();
    fs::set_permissions(&replaced, fs::Permissions::from_mode(0o640)).unwrap();
    fs::write(&removed, b"previous record").unwrap();
    fs::write(&owner, b"previous owner").unwrap();
    let lock = File::open(&owner).unwrap();
    let mut journal = Journal::begin(".arc-test-");
    fs::write(&replaced, b"arc settings").unwrap();
    journal
        .record(
            &replaced,
            Some(b"previous settings".to_vec()),
            Some(b"arc settings"),
        )
        .unwrap();
    fs::write(&created, b"identity").unwrap();
    journal.record(&created, None, Some(b"identity")).unwrap();
    fs::remove_file(&removed).unwrap();
    journal
        .record(&removed, Some(b"previous record".to_vec()), None)
        .unwrap();
    fs::write(&owner, b"arc owner").unwrap();
    journal
        .record_in_place(&owner, Some(b"previous owner".to_vec()), Some(b"arc owner"))
        .unwrap();
    let error = journal.finish(Err("injected failure.")).unwrap_err();
    assert_eq!(error, format!("injected failure. {RESTORED}"));
    assert_eq!(fs::read(&replaced).unwrap(), b"previous settings");
    assert_eq!(
        fs::metadata(&replaced).unwrap().permissions().mode() & 0o777,
        0o640
    );
    assert!(!created.exists());
    assert_eq!(fs::read(&removed).unwrap(), b"previous record");
    assert_eq!(fs::read(&owner).unwrap(), b"previous owner");
    // The flock sidecar keeps its inode.
    use std::os::unix::fs::MetadataExt;
    assert_eq!(
        lock.metadata().unwrap().ino(),
        fs::metadata(&owner).unwrap().ino()
    );
    assert_eq!(
        dir.names(),
        [".lock", "removed", "settings.json"].map(String::from)
    );
}

#[test]
fn a_failed_read_back_is_a_verification_failure_that_is_rolled_back() {
    let dir = Dir::new("verify");
    let path = dir.0.join("settings.json");
    fs::write(&path, b"previous").unwrap();
    let mut journal = Journal::begin(".arc-test-");
    fs::write(&path, b"tampered").unwrap();
    let error = journal
        .record(&path, Some(b"previous".to_vec()), Some(b"prepared"))
        .unwrap_err();
    assert_eq!(error, VERIFY_FAILED);
    let error = journal.finish(Err(error)).unwrap_err();
    assert!(error.ends_with(RESTORED), "{error}");
    assert_eq!(fs::read(&path).unwrap(), b"previous");
}

#[test]
fn another_writers_later_edit_is_kept_and_reported() {
    let dir = Dir::new("conflict");
    let path = dir.0.join("settings.json");
    fs::write(&path, b"previous").unwrap();
    let mut journal = Journal::begin(".arc-test-");
    fs::write(&path, b"arc").unwrap();
    journal
        .record(&path, Some(b"previous".to_vec()), Some(b"arc"))
        .unwrap();
    fs::write(&path, b"other writer").unwrap();
    let error = journal.finish(Err("injected.")).unwrap_err();
    assert!(error.contains("changed again and was kept"), "{error}");
    assert!(!error.contains(RESTORED), "{error}");
    assert_eq!(fs::read(&path).unwrap(), b"other writer");
    assert_eq!(dir.names(), ["settings.json"].map(String::from));
}

#[test]
fn a_signal_inside_the_window_is_held_then_rolls_back_and_is_consumed() {
    for (signal, cause) in [
        (libc::SIGINT, "Install cancelled by SIGINT."),
        (libc::SIGTERM, "Install cancelled by SIGTERM."),
    ] {
        let dir = Dir::new("signal");
        let path = dir.0.join("settings.json");
        let mut journal = Journal::begin(".arc-test-");
        fs::write(&path, b"arc").unwrap();
        journal.record(&path, None, Some(b"arc")).unwrap();
        // Thread-directed, so only this masked thread can receive it.
        // SAFETY: pthread_self names the live calling thread.
        assert_eq!(
            unsafe { libc::pthread_kill(libc::pthread_self(), signal) },
            0
        );
        let error = journal.finish(Ok(())).unwrap_err();
        assert_eq!(error, format!("{cause} {RESTORED}"));
        assert!(!path.exists());
        let mut pending = signal_set(&[]);
        // SAFETY: the output set is initialised.
        assert_eq!(unsafe { libc::sigpending(&mut pending) }, 0);
        assert_eq!(unsafe { libc::sigismember(&pending, signal) }, 0);
        let mut mask = signal_set(&[]);
        // SAFETY: a null new set only reads the current mask.
        unsafe { libc::pthread_sigmask(libc::SIG_BLOCK, std::ptr::null(), &mut mask) };
        assert_eq!(unsafe { libc::sigismember(&mask, signal) }, 0);
    }
}
