//! Lane B target (AT-PLG-02, ADR-013, R-002): the generated Codex public
//! package, `arcctl plugins package codex --out <dir>`, and its separation
//! from the user-trusted local `arcctl hooks install codex`. Built `arcctl`
//! runs with a cleared environment, a temporary HOME, an explicit PATH and
//! explicit, absent socket and database paths; the fixture is removed on
//! drop.
#![cfg(unix)]
#[path = "../../arc-daemon/tests/support/child_watchdog.rs"]
mod child_watchdog;
#[path = "../../arc-daemon/tests/support/instrumentation.rs"]
mod instrumentation;
#[path = "fixtures/codex_package/validator.rs"]
mod validator;

use serde_json::Value;
use std::{
    ffi::OsStr,
    fs,
    path::{Path, PathBuf},
    process::{Command, Output, Stdio},
};
use validator::{tree, validate, Entry};

/// A temporary HOME with an explicit PATH and explicit, absent daemon socket
/// and database paths: the local install never needs a daemon. Removed on
/// drop.
struct Fixture {
    root: PathBuf,
    home: PathBuf,
}

impl Fixture {
    fn new() -> Self {
        let root = std::env::temp_dir().join(format!(
            "arc-seam-{}",
            arc_core::process_identity::random_job_id().unwrap()
        ));
        let home = root.join("home");
        fs::create_dir_all(&home).unwrap();
        fs::create_dir_all(root.join("bin")).unwrap();
        Self { root, home }
    }

    /// Built `arcctl` with a cleared environment, run in HOME.
    fn arcctl<S: AsRef<OsStr>>(&self, args: impl IntoIterator<Item = S>) -> Output {
        let mut path = self.root.join("bin").into_os_string();
        path.push(":/usr/bin:/bin");
        let mut command = Command::new(env!("CARGO_BIN_EXE_arcctl"));
        command
            .args(args)
            .env_clear()
            .env("HOME", &self.home)
            .env("PATH", path)
            .env(arc_core::ARC_SOCKET_PATH, self.root.join("absent.sock"))
            .env(arc_core::ARC_DB_PATH, self.root.join("absent.sqlite3"))
            .current_dir(&self.home)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        instrumentation::forward(&mut command);
        child_watchdog::output(&mut command, "arcctl").unwrap()
    }

    /// `arcctl plugins package <vendor> --out <out>`.
    fn package(&self, vendor: &str, out: &Path) -> Output {
        self.arcctl([
            OsStr::new("plugins"),
            OsStr::new("package"),
            OsStr::new(vendor),
            OsStr::new("--out"),
            out.as_os_str(),
        ])
    }

    /// A generated Codex package at `root/<name>`, checked for success.
    fn generated(&self, name: &str) -> PathBuf {
        let out = self.root.join(name);
        let output = self.package("codex", &out);
        assert!(output.status.success(), "{output:?}");
        out
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}
/// Seam (VND-008): `arcctl hooks install codex --dry-run`, the separate
/// local path, prints the consent notice and writes nothing under HOME.
#[test]
fn seam_codex_local_install_dry_run_prints_the_consent_notice_and_writes_nothing() {
    let fixture = Fixture::new();
    let output = fixture.arcctl(["hooks", "install", "codex", "--scope", "user", "--dry-run"]);
    assert!(output.status.success(), "{output:?}");
    let text = String::from_utf8(output.stderr).unwrap();
    for line in [
        "ARC hook install notice for Codex (user scope). Nothing has been written yet.\n",
        &format!(
            "Runs on each tool call: '{}' hooks run codex",
            env!("CARGO_BIN_EXE_arcctl")
        ),
        "Pause: arcctl plugins disable codex\n",
        "Undo: arcctl hooks uninstall codex --scope user\n",
        "Dry run: nothing was written.\n",
    ] {
        assert!(text.contains(line), "missing {line:?}: {text}");
    }
    assert_eq!(std::fs::read_dir(&fixture.home).unwrap().count(), 0);
}

fn copy_tree(from: &Path, to: &Path) {
    for (path, entry) in tree(from) {
        match entry {
            Entry::Directory => fs::create_dir_all(to.join(path)).unwrap(),
            Entry::File(bytes) => {
                fs::create_dir_all(to.join(&path).parent().unwrap()).unwrap();
                fs::write(to.join(path), bytes).unwrap();
            }
            Entry::Symlink(target) => panic!("unexpected symlink {}", target.display()),
        }
    }
}

fn manifest(root: &Path) -> Value {
    serde_json::from_slice(&fs::read(root.join("plugin.json")).unwrap()).unwrap()
}

fn rewrite_manifest(root: &Path, edit: impl FnOnce(&mut Value)) {
    let mut value = manifest(root);
    edit(&mut value);
    fs::write(
        root.join("plugin.json"),
        serde_json::to_vec(&value).unwrap(),
    )
    .unwrap();
}

/// AT-PLG-02 item 1, ADR-013 item 1 (codex scope), R-002 item 1: every
/// generated file parses against the documented allowed key set, and the
/// full file tree holds no hooks key, no `hooks/` directory and no
/// `hooks.json`. The description names the separate local path.
#[test]
fn at_plg_02_codex_package_holds_only_documented_keys_and_no_local_hooks() {
    let fixture = Fixture::new();
    let out = fixture.root.join("package");
    let output = fixture.package("codex", &out);
    assert!(output.status.success(), "{output:?}");
    let stdout = String::from_utf8(output.stdout).unwrap();
    for line in [
        "  plugin.json\n",
        "  skills/arc-managed-exec/SKILL.md\n",
        "The package contains no hooks and changes no Codex settings.\n",
        "Next step, local hooks: arcctl hooks install codex --scope user",
    ] {
        assert!(stdout.contains(line), "missing {line:?}: {stdout}");
    }
    validate(&out).unwrap();
    let entries = tree(&out);
    let paths: Vec<_> = entries.keys().map(|path| path.to_str().unwrap()).collect();
    assert_eq!(
        paths,
        [
            "plugin.json",
            "skills",
            "skills/arc-managed-exec",
            "skills/arc-managed-exec/SKILL.md"
        ]
    );
    for (path, entry) in &entries {
        assert!(!path
            .iter()
            .any(|part| part == "hooks" || part == "hooks.json"));
        if let Entry::File(bytes) = entry {
            let text = String::from_utf8(bytes.clone()).unwrap();
            assert!(!text.contains("\"hooks\""), "{}: {text}", path.display());
            assert!(!text.contains("PreToolUse"), "{}: {text}", path.display());
        }
    }
    let value = manifest(&out);
    assert_eq!(value["$schema"], validator::SCHEMA);
    assert_eq!(value["name"], "arc");
    assert!(value.get("extensions").is_none(), "{value}");
    let description = value["description"].as_str().unwrap();
    assert!(description.contains("`arcctl hooks install codex --scope user`"));
    assert!(description.contains("installs no hooks"));
    for key in value.as_object().unwrap().keys() {
        assert!(validator::ROOT_KEYS.contains(&key.as_str()), "{key}");
    }
    assert!(fs::read_dir(&fixture.home).unwrap().next().is_none());
}

/// The validator can fail: an injected hooks key, at the root or under
/// `extensions.com.openai`, or an injected `hooks/hooks.json`, is rejected.
#[test]
fn at_plg_02_validator_rejects_an_injected_hooks_key_or_hooks_file() {
    let fixture = Fixture::new();
    let out = fixture.generated("package");
    validate(&out).unwrap();
    type Inject = Box<dyn Fn(&Path)>;
    let cases: [(&str, Inject); 5] = [
        (
            "openai-hooks",
            Box::new(|root| {
                rewrite_manifest(root, |value| {
                    value["extensions"] =
                        serde_json::json!({"com.openai": {"hooks": "./hooks/hooks.json"}});
                })
            }),
        ),
        (
            "root-hooks",
            Box::new(|root| rewrite_manifest(root, |value| value["hooks"] = serde_json::json!({}))),
        ),
        (
            "undocumented-key",
            Box::new(|root| rewrite_manifest(root, |value| value["skills"] = "./skills/".into())),
        ),
        (
            "hooks-file",
            Box::new(|root| {
                fs::create_dir_all(root.join("hooks")).unwrap();
                fs::write(root.join("hooks/hooks.json"), br#"{"hooks":{}}"#).unwrap();
            }),
        ),
        (
            "codex-overlay",
            Box::new(|root| {
                fs::create_dir_all(root.join(".codex-plugin")).unwrap();
                fs::write(root.join(".codex-plugin/plugin.json"), b"{}").unwrap();
            }),
        ),
    ];
    for (name, inject) in cases {
        let copy = fixture.root.join(format!("copy-{name}"));
        copy_tree(&out, &copy);
        validate(&copy).unwrap();
        inject(&copy);
        let error = validate(&copy).expect_err(name);
        assert!(!error.is_empty(), "{name}");
    }
}

/// Generation is deterministic: two packages, and a regenerated one, are
/// byte-identical, and no file holds a host path.
#[test]
fn at_plg_02_codex_package_generation_is_byte_identical() {
    let fixture = Fixture::new();
    let first = fixture.generated("first");
    let second = fixture.generated("second");
    assert_eq!(tree(&first), tree(&second));
    let before = tree(&first);
    let again = fixture.package("codex", &first);
    assert!(again.status.success(), "{again:?}");
    assert_eq!(tree(&first), before);
    let root = fixture.root.to_str().unwrap();
    for entry in before.values() {
        if let Entry::File(bytes) = entry {
            let text = String::from_utf8_lossy(bytes);
            assert!(!text.contains(root) && !text.contains("/Users/"), "{text}");
        }
    }
}

/// R-002 item 1, ADR-013 items 1 and 2, AT-PLG-02 item 2: a Codex profile
/// installed from the package alone, in the documented personal location,
/// has no hook settings and no ARC hook entry. Only the separate
/// `arcctl hooks install codex`, which prints the VND-008 consent notice,
/// adds the local hook, and it leaves the installed package unchanged.
#[test]
fn r_002_adr_013_package_alone_writes_no_hooks_and_only_hooks_install_adds_one() {
    let fixture = Fixture::new();
    let package = fixture.generated("package");
    let codex_home = fixture.home.join(".codex");
    let installed = codex_home.join("plugins/arc");
    copy_tree(&package, &installed);
    let marketplace = fixture.home.join(".agents/plugins/marketplace.json");
    fs::create_dir_all(marketplace.parent().unwrap()).unwrap();
    fs::write(
        &marketplace,
        include_str!("fixtures/codex_package/marketplace.json"),
    )
    .unwrap();
    let local_hook = |home: &Path| -> Vec<PathBuf> {
        tree(home)
            .into_iter()
            .filter(|(path, entry)| {
                path.file_name().unwrap() == "hooks.json"
                    || matches!(entry, Entry::File(bytes)
                        if String::from_utf8_lossy(bytes).contains("hooks run codex"))
            })
            .map(|(path, _)| path)
            .collect()
    };
    assert!(local_hook(&fixture.home).is_empty());
    assert!(!codex_home.join("hooks.json").exists());
    assert!(!codex_home.join("config.toml").exists());
    validate(&installed).unwrap();
    let package_bytes = tree(&installed);

    let output = fixture.arcctl(["hooks", "install", "codex", "--scope", "user"]);
    assert!(output.status.success(), "{output:?}");
    let notice = String::from_utf8(output.stderr).unwrap();
    for line in [
        "ARC hook install notice for Codex (user scope). Nothing has been written yet.\n",
        &format!(
            "Runs on each tool call: '{}' hooks run codex",
            env!("CARGO_BIN_EXE_arcctl")
        ),
        "Pause: arcctl plugins disable codex\n",
        "Undo: arcctl hooks uninstall codex --scope user\n",
    ] {
        assert!(notice.contains(line), "missing {line:?}: {notice}");
    }
    let hooks: Value =
        serde_json::from_slice(&fs::read(codex_home.join("hooks.json")).unwrap()).unwrap();
    let entries = hooks["hooks"]["PreToolUse"].as_array().unwrap();
    assert_eq!(entries.len(), 1, "{hooks}");
    let command = entries[0]["hooks"][0]["command"].as_str().unwrap();
    assert!(
        command.contains(" hooks run codex # ARC Codex hook id="),
        "{command}"
    );
    let added = local_hook(&fixture.home);
    assert!(!added.is_empty());
    for path in &added {
        assert!(
            path.starts_with(".codex") && path.parent() == Some(Path::new(".codex")),
            "local hook text outside the Codex settings: {}",
            path.display()
        );
    }
    assert_eq!(tree(&installed), package_bytes);
}

/// A non-empty `--out` that ARC did not write is refused with zero bytes
/// written, as is a symlinked entry in an earlier package; another vendor
/// is refused with the valid list.
#[test]
fn at_plg_02_package_refuses_a_foreign_out_directory_and_other_vendors() {
    let fixture = Fixture::new();
    let foreign = fixture.root.join("foreign");
    fs::create_dir_all(&foreign).unwrap();
    fs::write(foreign.join("notes.txt"), b"mine\n").unwrap();
    let own_manifest = fixture.root.join("own-manifest");
    fs::create_dir_all(&own_manifest).unwrap();
    fs::write(own_manifest.join("plugin.json"), br#"{"name":"mine"}"#).unwrap();
    let redirected = fixture.generated("redirected");
    let outside = fixture.root.join("outside.md");
    fs::write(&outside, b"outside\n").unwrap();
    let skill = redirected.join("skills/arc-managed-exec/SKILL.md");
    fs::remove_file(&skill).unwrap();
    std::os::unix::fs::symlink(&outside, &skill).unwrap();
    for out in [&foreign, &own_manifest, &redirected] {
        let before = tree(out);
        let output = fixture.package("codex", out);
        assert!(!output.status.success(), "{output:?}");
        assert!(output.stdout.is_empty());
        let stderr = String::from_utf8(output.stderr).unwrap();
        assert!(stderr.starts_with("PLUGINS_PACKAGE_REFUSED\n"), "{stderr}");
        assert!(stderr.contains("pass a new or empty directory"), "{stderr}");
        assert!(stderr.contains("Nothing was written."), "{stderr}");
        assert_eq!(tree(out), before);
    }
    assert_eq!(fs::read(&outside).unwrap(), b"outside\n");
    // Hook-only vendors have no registered package format. The refusal names
    // the supported list and the vendor's own hooks-install route; the
    // assertion is independent of which package formats the lanes enable.
    for vendor in ["cursor", "kiro"] {
        let out = fixture.root.join(vendor);
        let output = fixture.package(vendor, &out);
        assert!(!output.status.success(), "{output:?}");
        let stderr = String::from_utf8(output.stderr).unwrap();
        assert!(
            stderr.starts_with("PLUGINS_PACKAGE_UNSUPPORTED_VENDOR\n"),
            "{stderr}"
        );
        assert!(
            stderr.contains("ARC generates a marketplace package only for:"),
            "{stderr}"
        );
        assert!(
            stderr.contains(&format!("arcctl hooks install {vendor}")),
            "{stderr}"
        );
        assert!(stderr.contains("Nothing was written."), "{stderr}");
        assert!(!out.exists());
    }
}
