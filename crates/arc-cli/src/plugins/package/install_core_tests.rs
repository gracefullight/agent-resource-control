//! The install core against a temporary workspace: workspace scope only,
//! so no test reads HOME, and the record is captured instead of sent.
use super::*;
use crate::hooks::install_notice::transaction::RESTORED;
use arc_ipc::plugins::install_record::InstallOutcome;
use std::collections::BTreeMap;

const USER_SETTINGS: &[u8] = b"{\"user\": true}\n";
const MARK: &[u8] = b"ARC registration\n";

struct Fixture {
    workspace: PathBuf,
}

impl Fixture {
    fn new() -> Self {
        let workspace = std::env::temp_dir().join(format!(
            "arc-install-core-{}",
            arc_core::process_identity::random_job_id().unwrap()
        ));
        fs::create_dir_all(workspace.join(".vendor")).unwrap();
        let workspace = fs::canonicalize(workspace).unwrap();
        fs::write(workspace.join(".vendor/settings.json"), USER_SETTINGS).unwrap();
        Self { workspace }
    }

    fn root(&self) -> PathBuf {
        self.workspace.join(".vendor/extensions/arc")
    }

    /// A pure append edit and its exact inverse.
    fn edit(&self, path: PathBuf) -> SettingsEdit {
        SettingsEdit {
            path,
            role: "settings registration",
            install: Box::new(|bytes| Ok([bytes.unwrap_or_default(), MARK].concat())),
            uninstall: Box::new(|bytes| {
                let kept = bytes.strip_suffix(MARK).ok_or("no ARC registration")?;
                Ok((!kept.is_empty()).then(|| kept.to_vec()))
            }),
        }
    }

    fn plan(&self, settings: Vec<SettingsEdit>) -> Plan<'_> {
        Plan {
            vendor: VendorId::QwenCode,
            scope: Scope::Workspace,
            workspace: Some(&self.workspace),
            root: self.root(),
            files: vec![
                ("manifest.json".into(), b"{\"name\": \"arc\"}\n".to_vec()),
                ("hooks/hooks.json".into(), b"{}\n".to_vec()),
            ],
            settings,
            notice: PackageNotice {
                command: Some("'/bin/arcctl' hooks run qwen-code".into()),
                see: "each shell command",
                change: "the command it runs",
            },
        }
    }

    /// Every directory and file below the workspace.
    fn tree(&self) -> BTreeMap<PathBuf, Option<Vec<u8>>> {
        let mut tree = BTreeMap::new();
        let mut pending = vec![self.workspace.clone()];
        while let Some(dir) = pending.pop() {
            for entry in fs::read_dir(&dir).unwrap() {
                let path = entry.unwrap().path();
                let relative = path.strip_prefix(&self.workspace).unwrap().to_path_buf();
                if path.is_dir() {
                    tree.insert(relative, None);
                    pending.push(path);
                } else {
                    tree.insert(relative, Some(fs::read(&path).unwrap()));
                }
            }
        }
        tree
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.workspace);
    }
}

/// Captures the output and, when the notice is written, whether anything
/// had been written yet.
struct Probe {
    root: PathBuf,
    settings: PathBuf,
    text: Vec<u8>,
    clean_at_notice: Option<bool>,
}

impl Write for Probe {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        if String::from_utf8_lossy(buf).contains("Nothing has been written yet.") {
            self.clean_at_notice = Some(
                fs::symlink_metadata(&self.root).is_err()
                    && fs::read(&self.settings).unwrap() == USER_SETTINGS,
            );
        }
        self.text.extend_from_slice(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn run(
    fixture: &Fixture,
    action: impl FnOnce(&mut Effects<'_>) -> Result<(), String>,
) -> (Result<(), String>, Probe, Vec<InstallRecord>) {
    let mut probe = Probe {
        root: fixture.root(),
        settings: fixture.workspace.join(".vendor/settings.json"),
        text: Vec::new(),
        clean_at_notice: None,
    };
    let mut records = Vec::new();
    let context = HookContext {
        executable: std::env::current_exe().ok(),
    };
    let mut capture = |row: &InstallRecord| records.push(row.clone());
    let result = action(&mut Effects {
        out: &mut probe,
        record: &mut capture,
        context: &context,
    });
    (result, probe, records)
}

fn validate(files: &[PackageFile]) -> Result<(), String> {
    files
        .iter()
        .any(|(path, _)| path == "manifest.json")
        .then_some(())
        .ok_or_else(|| "no manifest.json".into())
}

/// VND-008 layout: the notice is printed while nothing is written, lists
/// every package file and settings file, and ends with Pause and the
/// verbatim Undo; the install records one passed review and prints the
/// Undo and next step. Running that Undo restores every byte, and removes
/// the settings file ARC created and the package directories.
#[test]
fn notice_precedes_the_first_write_and_the_printed_undo_restores_every_byte() {
    let fixture = Fixture::new();
    let before = fixture.tree();
    let edits = || {
        vec![
            fixture.edit(fixture.workspace.join(".vendor/settings.json")),
            fixture.edit(fixture.workspace.join(".vendor/created.json")),
        ]
    };
    let plan = fixture.plan(edits());
    let (result, probe, records) = run(&fixture, |effects| install(&plan, effects, false));
    result.unwrap();
    assert_eq!(probe.clean_at_notice, Some(true));
    let text = String::from_utf8(probe.text).unwrap();
    let undo = format!(
        "Undo: arcctl plugins uninstall qwen-code --scope workspace --workspace '{}'\n",
        fixture.workspace.display()
    );
    for line in [
        "ARC package install notice for Qwen Code (workspace scope). Nothing has been written yet.\nFiles:\n",
        &format!("  {} (package file)\n", fixture.root().join("hooks/hooks.json").display()),
        "Runs on each tool call: '/bin/arcctl' hooks run qwen-code\n",
        "Pause: arcctl plugins disable qwen-code\n",
        "Trust review: passed.\n",
        "Installed the ARC package for Qwen Code (workspace scope, ",
        "Next step: arcctl plugins health\n",
    ] {
        assert!(text.contains(line), "missing {line:?}: {text}");
    }
    assert_eq!(text.matches(&undo).count(), 2, "{text}");
    assert_eq!(records.len(), 1);
    assert_eq!(records[0].outcome, InstallOutcome::Passed);
    assert_eq!(
        records[0].settings_path,
        fixture.root().display().to_string()
    );
    assert_eq!(
        fs::read(fixture.root().join("hooks/hooks.json")).unwrap(),
        b"{}\n"
    );
    assert_eq!(
        fs::read(fixture.workspace.join(".vendor/settings.json")).unwrap(),
        [USER_SETTINGS, MARK].concat()
    );

    let plan = fixture.plan(edits());
    let (result, probe, _) = run(&fixture, |effects| {
        uninstall(&plan, &validate, effects, false)
    });
    result.unwrap();
    assert!(String::from_utf8(probe.text)
        .unwrap()
        .contains("Removed the ARC package for Qwen Code"));
    assert_eq!(fixture.tree(), before);
}

/// `--dry-run` prints the notice and the review, records nothing and
/// leaves the workspace byte-identical; so does an uninstall dry run.
#[test]
fn dry_run_prints_the_notice_and_review_and_writes_nothing() {
    let fixture = Fixture::new();
    let before = fixture.tree();
    let plan = fixture.plan(vec![
        fixture.edit(fixture.workspace.join(".vendor/settings.json"))
    ]);
    let (result, probe, records) = run(&fixture, |effects| install(&plan, effects, true));
    result.unwrap();
    let text = String::from_utf8(probe.text).unwrap();
    assert!(text.contains("Nothing has been written yet."), "{text}");
    assert!(text.contains("Trust review: passed."), "{text}");
    assert!(text.ends_with("Dry run: nothing was written.\n"), "{text}");
    assert!(records.is_empty());
    assert_eq!(fixture.tree(), before);

    let (result, _, _) = run(&fixture, |effects| install(&plan, effects, false));
    result.unwrap();
    let installed = fixture.tree();
    let (result, probe, _) = run(&fixture, |effects| {
        uninstall(&plan, &validate, effects, true)
    });
    result.unwrap();
    assert!(String::from_utf8(probe.text)
        .unwrap()
        .ends_with("Dry run: nothing was written.\n"));
    assert_eq!(fixture.tree(), installed);
}

/// A write that fails inside the journal window, after the package files
/// and the user's settings were written, restores every previous byte and
/// removes the directories the install created.
#[test]
fn a_failure_inside_the_window_restores_every_previous_byte() {
    let fixture = Fixture::new();
    let before = fixture.tree();
    // The second edit's parent is a package file, so publishing it fails
    // after everything else is in place.
    let blocked = fixture.root().join("manifest.json/blocked.json");
    let plan = fixture.plan(vec![
        fixture.edit(fixture.workspace.join(".vendor/settings.json")),
        fixture.edit(blocked),
    ]);
    let (result, _, records) = run(&fixture, |effects| install(&plan, effects, false));
    let error = result.unwrap_err();
    assert!(error.ends_with(RESTORED), "{error}");
    assert_eq!(
        records.len(),
        1,
        "the passed review was recorded before the window"
    );
    assert_eq!(fixture.tree(), before);
}

/// An occupied install root, a package path that leaves the root, and an
/// installed tree the format does not accept are refused with nothing
/// changed; `--package` refuses a symlinked entry.
#[test]
fn refusals_change_nothing() {
    let fixture = Fixture::new();
    fs::create_dir_all(fixture.root()).unwrap();
    fs::write(fixture.root().join("notes.txt"), b"mine\n").unwrap();
    let before = fixture.tree();
    let plan = fixture.plan(Vec::new());
    let (result, probe, records) = run(&fixture, |effects| install(&plan, effects, false));
    assert!(result.unwrap_err().starts_with("PLUGINS_INSTALL_PRESENT\n"));
    assert!(probe.text.is_empty() && records.is_empty());
    let (result, _, _) = run(&fixture, |effects| {
        uninstall(&plan, &validate, effects, false)
    });
    assert!(result.unwrap_err().contains("nothing was changed"));
    assert_eq!(fixture.tree(), before);

    let mut escaping = fixture.plan(Vec::new());
    escaping.root = fixture.workspace.join(".vendor/other");
    escaping
        .files
        .push(("../escape.json".into(), b"{}".to_vec()));
    let (result, _, _) = run(&fixture, |effects| install(&escaping, effects, false));
    assert!(result.unwrap_err().contains("leaves the package root"));
    assert_eq!(fixture.tree(), before);

    std::os::unix::fs::symlink(
        fixture.workspace.join(".vendor/settings.json"),
        fixture.root().join("link"),
    )
    .unwrap();
    let error = read_package_dir(&fixture.root()).unwrap_err();
    assert!(error.contains("link"), "{error}");
    fs::remove_file(fixture.root().join("link")).unwrap();
    assert_eq!(
        read_package_dir(&fixture.root()).unwrap(),
        vec![("notes.txt".to_owned(), b"mine\n".to_vec())]
    );
}
