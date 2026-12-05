//! The contract seam of Lane C: the existing Codex public package, now
//! generated through the package registry, is still the documented
//! hook-free package, byte-identical across runs. Exercises existing
//! behaviour only.
use crate::{child_watchdog, instrumentation, validator};
use std::{
    fs,
    path::PathBuf,
    process::{Command, Output, Stdio},
};

struct Fixture {
    root: PathBuf,
}

impl Fixture {
    fn new() -> Self {
        let root = std::env::temp_dir().join(format!(
            "arc-plugin-update-{}",
            arc_core::process_identity::random_job_id().unwrap()
        ));
        fs::create_dir_all(root.join("home")).unwrap();
        Self { root }
    }

    /// `arcctl plugins package codex --out <root>/<name>`.
    fn package(&self, name: &str) -> (PathBuf, Output) {
        let out = self.root.join(name);
        let mut command = Command::new(env!("CARGO_BIN_EXE_arcctl"));
        command
            .args(["plugins", "package", "codex", "--out"])
            .arg(&out)
            .env_clear()
            .env("HOME", self.root.join("home"))
            .env("PATH", "/usr/bin:/bin")
            .env(arc_core::ARC_SOCKET_PATH, self.root.join("absent.sock"))
            .env(arc_core::ARC_DB_PATH, self.root.join("absent.sqlite3"))
            .current_dir(&self.root)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        instrumentation::forward(&mut command);
        (out, child_watchdog::output(&mut command, "arcctl").unwrap())
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

#[test]
fn plugin_update_seam_codex_package_through_the_registry_is_unchanged() {
    let fixture = Fixture::new();
    let (first, output) = fixture.package("first");
    assert!(output.status.success(), "{output:?}");
    let stdout = String::from_utf8(output.stdout).unwrap();
    assert!(
        stdout.starts_with("Wrote the Codex public package to "),
        "{stdout}"
    );
    assert!(stdout.contains("The package contains no hooks and changes no Codex settings.\n"));
    validator::validate(&first).unwrap();
    let (second, output) = fixture.package("second");
    assert!(output.status.success(), "{output:?}");
    assert_eq!(validator::tree(&first), validator::tree(&second));
    let paths: Vec<_> = validator::tree(&first).into_keys().collect();
    assert_eq!(
        paths,
        [
            "plugin.json",
            "skills",
            "skills/arc-managed-exec",
            "skills/arc-managed-exec/SKILL.md"
        ]
        .map(PathBuf::from)
    );
    assert!(fs::read_dir(fixture.root.join("home"))
        .unwrap()
        .next()
        .is_none());
}
