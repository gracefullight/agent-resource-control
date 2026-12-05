//! The shared installer against a fixture vendor. Every test works in its own
//! directory under the host temp root and never reads HOME or a real vendor
//! configuration.
use super::{
    configure, configure_with_checkpoint, hook_command, identity_path, installed_command,
    owned_entry, read_identity, transaction, HookContext, InstallAction, JsonHookSpec,
};
use serde_json::{json, Value};
use std::{
    fs,
    os::unix::fs::{symlink, PermissionsExt},
    path::{Path, PathBuf},
};

const MARKER: &str = "# ARC Fixture hook id=";

fn fixture_entry(command: &str) -> Value {
    json!({"matcher": "Bash", "hooks": [{"type": "command", "command": command}]})
}

const SPEC: JsonHookSpec = JsonHookSpec {
    id: "fixture-vendor",
    command_suffix: " hooks run fixture-vendor # ARC Fixture hook",
    marker: MARKER,
    entries_path: &["hooks", "PreToolUse"],
    entry: fixture_entry,
};

/// Unrelated settings in the form the installer writes: sorted keys, two-space
/// indent, a trailing newline, odd number lexemes and two user hooks.
const ORIGINAL: &str = r#"{
  "hooks": {
    "PostToolUse": [
      {
        "hooks": [
          {
            "command": "echo after",
            "type": "command"
          }
        ],
        "matcher": "Edit"
      }
    ],
    "PreToolUse": [
      {
        "hooks": [
          {
            "command": "echo first",
            "timeout": 5,
            "type": "command"
          }
        ],
        "matcher": "Bash"
      },
      {
        "hooks": [
          {
            "command": "echo second",
            "type": "command"
          }
        ],
        "matcher": "Write|Edit"
      }
    ]
  },
  "model": {
    "big": 12345678901234567890,
    "ratio": 1.0e3,
    "unicode": "café ✓"
  },
  "theme": "dark"
}
"#;

/// A scratch directory removed on every exit path.
struct Directory(PathBuf);

impl Directory {
    fn new() -> Self {
        let random = arc_core::process_identity::random_job_id().unwrap();
        let path = std::env::temp_dir().join(format!(
            "arc-json-hooks-{}-{}",
            std::process::id(),
            &random[..12]
        ));
        fs::create_dir(&path).unwrap();
        Self(path)
    }

    fn path(&self) -> &Path {
        &self.0
    }

    /// A temporary executable standing in for arcctl.
    fn context(&self, directory: &str) -> HookContext {
        let parent = self.0.join(directory);
        fs::create_dir_all(&parent).unwrap();
        let executable = parent.join("arcctl");
        fs::write(&executable, "#!/bin/sh\n").unwrap();
        fs::set_permissions(&executable, fs::Permissions::from_mode(0o755)).unwrap();
        HookContext {
            executable: Some(executable),
        }
    }

    fn names(&self) -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(&self.0)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    }
}

impl Drop for Directory {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn install(settings: &Path, context: &HookContext) -> Result<(), &'static str> {
    configure(&SPEC, InstallAction::Install, settings, context)
}

fn uninstall(settings: &Path, context: &HookContext) -> Result<(), &'static str> {
    configure(&SPEC, InstallAction::Uninstall, settings, context)
}

fn no_temporaries(directory: &Directory) {
    let leftovers: Vec<_> = directory
        .names()
        .into_iter()
        .filter(|name| name.ends_with(".tmp"))
        .collect();
    assert!(leftovers.is_empty(), "temporary files left: {leftovers:?}");
}

#[test]
fn install_then_uninstall_restores_the_original_bytes() {
    let directory = Directory::new();
    let context = directory.context("bin");
    let settings = directory.path().join("settings.json");
    fs::write(&settings, ORIGINAL).unwrap();

    install(&settings, &context).unwrap();
    let installed = fs::read_to_string(&settings).unwrap();
    assert!(installed.contains("12345678901234567890"));
    assert!(installed.contains("1.0e3"));
    assert!(installed.contains(" hooks run fixture-vendor # ARC Fixture hook id="));
    assert!(installed.find("echo first").unwrap() < installed.find("echo second").unwrap());
    assert!(installed.find("echo second").unwrap() < installed.find(MARKER).unwrap());
    assert!(identity_path(&SPEC, &settings).is_file());

    uninstall(&settings, &context).unwrap();
    assert_eq!(fs::read_to_string(&settings).unwrap(), ORIGINAL);
    assert!(!identity_path(&SPEC, &settings).exists());
    no_temporaries(&directory);
}

#[test]
fn uninstall_removes_what_arc_created_and_restores_what_existed_byte_for_byte() {
    let directory = Directory::new();
    let context = directory.context("bin");
    // A file ARC created goes, with its containers; the identity goes too.
    let created = directory.path().join("nested").join("settings.json");
    install(&created, &context).unwrap();
    let document: Value = serde_json::from_slice(&fs::read(&created).unwrap()).unwrap();
    assert_eq!(document["hooks"]["PreToolUse"].as_array().unwrap().len(), 1);
    uninstall(&created, &context).unwrap();
    assert!(!created.exists());
    assert!(!identity_path(&SPEC, &created).exists());
    // Each container ARC created goes; one that existed stays, even empty.
    for (original, installed_keys) in [
        ("{\n  \"theme\": \"dark\"\n}\n", ["hooks", "theme"]),
        (
            "{\n  \"hooks\": {\n    \"Stop\": []\n  }\n}\n",
            ["hooks", "hooks"],
        ),
        (
            "{\n  \"hooks\": {\n    \"PreToolUse\": []\n  }\n}\n",
            ["hooks", "hooks"],
        ),
    ] {
        let settings = directory.path().join("settings.json");
        fs::write(&settings, original).unwrap();
        install(&settings, &context).unwrap();
        let document: Value = serde_json::from_slice(&fs::read(&settings).unwrap()).unwrap();
        for key in installed_keys {
            assert!(document.get(key).is_some(), "{original}: {key}");
        }
        assert_eq!(document["hooks"]["PreToolUse"].as_array().unwrap().len(), 1);
        uninstall(&settings, &context).unwrap();
        assert_eq!(fs::read_to_string(&settings).unwrap(), original);
        assert!(!identity_path(&SPEC, &settings).exists());
    }
    // A user's entry in a container ARC created keeps the container.
    let settings = directory.path().join("kept.json");
    install(&settings, &context).unwrap();
    let mut document: Value = serde_json::from_slice(&fs::read(&settings).unwrap()).unwrap();
    let mine = fixture_entry("echo mine");
    document["hooks"]["PreToolUse"]
        .as_array_mut()
        .unwrap()
        .push(mine.clone());
    fs::write(&settings, serde_json::to_vec_pretty(&document).unwrap()).unwrap();
    uninstall(&settings, &context).unwrap();
    let left: Value = serde_json::from_slice(&fs::read(&settings).unwrap()).unwrap();
    assert_eq!(left, json!({"hooks": {"PreToolUse": [mine]}}));
    no_temporaries(&directory);
}

#[test]
fn uninstalling_without_an_identity_changes_nothing() {
    let directory = Directory::new();
    let context = directory.context("bin");
    let settings = directory.path().join("settings.json");
    fs::write(&settings, ORIGINAL).unwrap();

    uninstall(&settings, &context).unwrap();
    assert_eq!(fs::read_to_string(&settings).unwrap(), ORIGINAL);
    assert!(!identity_path(&SPEC, &settings).exists());
}

#[test]
fn a_second_install_changes_no_byte() {
    let directory = Directory::new();
    let context = directory.context("bin");
    let settings = directory.path().join("settings.json");
    fs::write(&settings, ORIGINAL).unwrap();

    install(&settings, &context).unwrap();
    let settings_bytes = fs::read(&settings).unwrap();
    let identity_bytes = fs::read(identity_path(&SPEC, &settings)).unwrap();

    install(&settings, &context).unwrap();
    assert_eq!(fs::read(&settings).unwrap(), settings_bytes);
    assert_eq!(
        fs::read(identity_path(&SPEC, &settings)).unwrap(),
        identity_bytes
    );
    let marked = String::from_utf8(settings_bytes)
        .unwrap()
        .matches(MARKER)
        .count();
    assert_eq!(marked, 1);
    no_temporaries(&directory);
}

#[test]
fn a_moved_executable_updates_the_one_arc_entry_in_place() {
    let directory = Directory::new();
    let first = directory.context("first");
    let second = directory.context("second");
    let settings = directory.path().join("settings.json");
    fs::write(&settings, ORIGINAL).unwrap();

    install(&settings, &first).unwrap();
    install(&settings, &second).unwrap();
    let text = fs::read_to_string(&settings).unwrap();
    assert_eq!(text.matches(MARKER).count(), 1);
    assert!(text.contains(&format!(
        "{}/second/arcctl",
        directory.path().to_str().unwrap()
    )));
    let bytes = fs::read(identity_path(&SPEC, &settings)).unwrap();
    let identity = read_identity(&SPEC, Some(&bytes)).unwrap().unwrap();
    assert_eq!(identity.commands.len(), 2);

    uninstall(&settings, &second).unwrap();
    assert_eq!(fs::read_to_string(&settings).unwrap(), ORIGINAL);
}

#[test]
fn a_hand_written_marked_entry_is_refused_and_left_alone() {
    let directory = Directory::new();
    let context = directory.context("bin");
    let settings = directory.path().join("settings.json");
    let marked = "'/usr/bin/arcctl' hooks run fixture-vendor # ARC Fixture hook id=0123456789abcdef0123456789abcdef";
    let hand_written = format!(
        "{{\n  \"hooks\": {{\n    \"PreToolUse\": [\n      {{\n        \"hooks\": [\n          {{\n            \"command\": \"{marked}\",\n            \"type\": \"command\"\n          }}\n        ],\n        \"matcher\": \"Bash\"\n      }}\n    ]\n  }}\n}}\n"
    );
    fs::write(&settings, &hand_written).unwrap();

    for action in [InstallAction::Install, InstallAction::Uninstall] {
        let error = configure(&SPEC, action, &settings, &context).unwrap_err();
        assert!(error.starts_with("Ambiguous ARC hook"), "{error}");
        assert_eq!(fs::read_to_string(&settings).unwrap(), hand_written);
        assert!(!identity_path(&SPEC, &settings).exists());
    }
}

#[test]
fn a_marked_copy_beside_the_installed_entry_is_refused() {
    let directory = Directory::new();
    let context = directory.context("bin");
    let settings = directory.path().join("settings.json");
    fs::write(&settings, ORIGINAL).unwrap();
    install(&settings, &context).unwrap();

    // A user-authored copy of the hook elsewhere in the document.
    let mut document: Value = serde_json::from_slice(&fs::read(&settings).unwrap()).unwrap();
    let copy = document["hooks"]["PreToolUse"][2].clone();
    document["hooks"]["PostToolUse"]
        .as_array_mut()
        .unwrap()
        .push(copy);
    let edited = serde_json::to_vec_pretty(&document).unwrap();
    fs::write(&settings, &edited).unwrap();
    let identity = fs::read(identity_path(&SPEC, &settings)).unwrap();

    for action in [InstallAction::Install, InstallAction::Uninstall] {
        let error = configure(&SPEC, action, &settings, &context).unwrap_err();
        assert!(error.starts_with("Ambiguous ARC hook"), "{error}");
        assert_eq!(fs::read(&settings).unwrap(), edited);
        assert_eq!(fs::read(identity_path(&SPEC, &settings)).unwrap(), identity);
    }
}

#[test]
fn installed_command_reports_arcs_one_based_position() {
    let directory = Directory::new();
    let context = directory.context("bin");
    let settings = directory.path().join("settings.json");
    assert_eq!(installed_command(&SPEC, &settings), None);
    fs::write(&settings, ORIGINAL).unwrap();
    assert_eq!(installed_command(&SPEC, &settings), None);

    install(&settings, &context).unwrap();
    let (position, command) = installed_command(&SPEC, &settings).unwrap();
    assert_eq!(position, 3);
    let executable = context.executable.as_ref().unwrap().to_str().unwrap();
    assert!(command.starts_with(&format!("'{executable}' hooks run fixture-vendor ")));
    let bytes = fs::read(identity_path(&SPEC, &settings)).unwrap();
    let identity = read_identity(&SPEC, Some(&bytes)).unwrap().unwrap();
    assert_eq!(identity.commands.as_slice(), std::slice::from_ref(&command));
    assert_eq!(
        command,
        hook_command(&SPEC, &format!("'{executable}'"), &identity.id)
    );
    assert!(owned_entry(
        &SPEC,
        &fixture_entry(&command),
        &identity.commands
    ));
    assert!(!owned_entry(
        &SPEC,
        &fixture_entry("echo first"),
        &identity.commands
    ));

    // Without a sidecar the marker recogniser applies.
    fs::remove_file(identity_path(&SPEC, &settings)).unwrap();
    assert_eq!(installed_command(&SPEC, &settings), Some((3, command)));
}

#[test]
fn a_relative_settings_path_is_rejected() {
    let directory = Directory::new();
    let context = directory.context("bin");
    let error = install(Path::new("relative/settings.json"), &context).unwrap_err();
    assert!(error.contains("must be absolute"), "{error}");
}

#[test]
fn an_unavailable_executable_is_rejected_before_any_write() {
    let directory = Directory::new();
    let settings = directory.path().join("settings.json");
    fs::write(&settings, ORIGINAL).unwrap();
    let context = HookContext {
        executable: Some(directory.path().join("missing")),
    };
    assert!(install(&settings, &context).is_err());
    assert_eq!(fs::read_to_string(&settings).unwrap(), ORIGINAL);
    assert!(!identity_path(&SPEC, &settings).exists());
}

#[test]
fn an_executable_path_with_an_apostrophe_round_trips_through_the_identity() {
    let directory = Directory::new();
    let context = directory.context("o'brien");
    let settings = directory.path().join("settings.json");
    fs::write(&settings, ORIGINAL).unwrap();

    install(&settings, &context).unwrap();
    let bytes = fs::read(identity_path(&SPEC, &settings)).unwrap();
    assert!(read_identity(&SPEC, Some(&bytes)).unwrap().is_some());
    uninstall(&settings, &context).unwrap();
    assert_eq!(fs::read_to_string(&settings).unwrap(), ORIGINAL);
}

#[test]
fn a_tampered_identity_is_refused() {
    let directory = Directory::new();
    let context = directory.context("bin");
    let settings = directory.path().join("settings.json");
    fs::write(&settings, ORIGINAL).unwrap();
    fs::write(
        identity_path(&SPEC, &settings),
        r#"{"id":"0123456789abcdef0123456789abcdef","commands":["rm -rf /"]}"#,
    )
    .unwrap();

    let error = install(&settings, &context).unwrap_err();
    assert!(error.starts_with("Invalid vendor hook identity"), "{error}");
    assert_eq!(fs::read_to_string(&settings).unwrap(), ORIGINAL);
}

#[test]
fn a_settings_symlink_is_followed_not_replaced() {
    let directory = Directory::new();
    let context = directory.context("bin");
    let real = directory.path().join("real.json");
    let link = directory.path().join("link.json");
    fs::write(&real, ORIGINAL).unwrap();
    symlink(&real, &link).unwrap();

    install(&link, &context).unwrap();
    assert!(fs::symlink_metadata(&link)
        .unwrap()
        .file_type()
        .is_symlink());
    assert!(fs::read_to_string(&real).unwrap().contains(MARKER));
    assert!(identity_path(&SPEC, &real).is_file());
    assert!(!identity_path(&SPEC, &link).exists());
    assert_eq!(installed_command(&SPEC, &link).unwrap().0, 3);

    uninstall(&link, &context).unwrap();
    assert!(fs::symlink_metadata(&link)
        .unwrap()
        .file_type()
        .is_symlink());
    assert_eq!(fs::read_to_string(&real).unwrap(), ORIGINAL);
}

#[test]
fn a_concurrent_edit_before_publication_rolls_the_sidecar_back() {
    let directory = Directory::new();
    let context = directory.context("bin");
    let settings = directory.path().join("settings.json");
    fs::write(&settings, ORIGINAL).unwrap();

    let error = configure_with_checkpoint(
        &SPEC,
        InstallAction::Install,
        &settings,
        &context,
        || {},
        || {},
        || {
            // A writer that does not honour ARC's lock edits the file after
            // the sidecar was created and before ARC replaces the settings.
            let mut bytes = fs::read(&settings).unwrap();
            bytes.push(b'\n');
            fs::write(&settings, bytes).unwrap();
        },
    )
    .unwrap_err();
    assert!(error.contains("previous settings restored"), "{error}");
    assert_eq!(
        fs::read_to_string(&settings).unwrap(),
        format!("{ORIGINAL}\n")
    );
    assert!(!identity_path(&SPEC, &settings).exists());
    no_temporaries(&directory);
}

#[test]
fn a_failed_cleanup_after_publication_restores_the_previous_bytes() {
    let directory = Directory::new();
    let context = directory.context("bin");
    let settings = directory.path().join("settings.json");
    fs::write(&settings, ORIGINAL).unwrap();

    // After ARC's bytes are published, turn the displaced temporary into a
    // non-empty directory so removing it fails: the journal must still undo
    // the published settings.
    let target = settings.clone();
    transaction::AFTER_PUBLISH.with(|armed| {
        *armed.borrow_mut() = Some((
            target,
            Box::new(|temporary: &Path| {
                fs::remove_file(temporary).unwrap();
                fs::create_dir(temporary).unwrap();
                fs::write(temporary.join("keep"), b"x").unwrap();
            }),
        ));
    });
    let error = install(&settings, &context).unwrap_err();
    assert!(error.contains("previous settings restored"), "{error}");
    assert_eq!(fs::read_to_string(&settings).unwrap(), ORIGINAL);
    assert!(!identity_path(&SPEC, &settings).exists());
}

#[path = "number_tests.rs"]
mod number_tests;
