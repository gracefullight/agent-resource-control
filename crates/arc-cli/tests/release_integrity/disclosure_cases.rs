//! NFR-024 item 10 (SRS L2588; closing.md "Phase 5 stable release"): every
//! adapter package entry of the release manifest carries that adapter's
//! permission disclosure, taken from the same source its `arcctl plugins
//! install` notice prints, and `arcctl release verify` refuses a missing or
//! altered disclosure, naming the adapter and exiting non-zero.
use crate::support::{passed, refused, Release, PACKAGED};
use serde_json::Value;
use std::fs;

const VERIFY: &str = "RELEASE_VERIFY_REFUSED";

fn rewrite(release: &Release, edit: impl FnOnce(&mut Value)) {
    let mut manifest = release.manifest_json();
    edit(&mut manifest);
    let mut bytes = serde_json::to_vec_pretty(&manifest).unwrap();
    bytes.push(b'\n');
    fs::write(&release.manifest, bytes).unwrap();
}

fn adapter<'a>(manifest: &'a mut Value, vendor: &str) -> &'a mut Value {
    manifest["adapters"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|entry| entry["vendor"] == vendor)
        .unwrap_or_else(|| panic!("no {vendor} adapter entry"))
}

/// The disclosure of each of the seven packaged adapters equals what its
/// install notice (`arcctl plugins install <vendor> --dry-run`) prints: the
/// hook command, Can see, Can change and every path it writes, written
/// `~/`-relative with no fixture HOME path. A signed manifest verifies; an
/// altered disclosure is refused as `changed` even when re-signed with the
/// pinned key, and a missing disclosure or adapter entry as
/// `completeness`, each naming `adapters/<vendor>`.
#[test]
fn nfr_024_item_10_adapter_permission_disclosure_is_carried_and_verified() {
    let release = Release::new();
    let written = release.write_manifest();
    assert!(written.status.success(), "{written:?}");
    let manifest = release.manifest_json();
    let home = release.rig.home.display().to_string();
    let adapters = manifest["adapters"].as_array().unwrap();
    assert_eq!(adapters.len(), PACKAGED.len());
    for vendor in PACKAGED {
        let entry = adapters.iter().find(|a| a["vendor"] == vendor).unwrap();
        let disclosure = &entry["permissions"];
        assert!(disclosure.is_object(), "{vendor}: {entry}");
        let dry = release.arcctl(&["plugins", "install", vendor, "--dry-run"]);
        assert!(dry.status.success(), "{vendor}: {dry:?}");
        let notice = String::from_utf8(dry.stderr).unwrap();
        for (field, label) in [("can_see", "Can see: "), ("can_change", "Can change: ")] {
            let text = disclosure[field].as_str().unwrap();
            assert!(!text.is_empty(), "{vendor} {field}");
            assert!(
                notice.contains(&format!("{label}{text}\n")),
                "{vendor} {field}: {notice}"
            );
        }
        match disclosure["hooks"].as_str() {
            Some(command) => assert!(
                notice.contains(&format!("Runs on each tool call: {command}\n")),
                "{vendor}: {notice}"
            ),
            None => assert!(!notice.contains("Runs on each tool call:"), "{vendor}"),
        }
        let writes = disclosure["writes"].as_array().unwrap();
        assert!(!writes.is_empty(), "{vendor}");
        for line in writes {
            let line = line.as_str().unwrap();
            let path = line.split(" (").next().unwrap();
            let relative = path
                .strip_prefix("~/")
                .unwrap_or_else(|| panic!("{vendor}: {line}"));
            assert!(
                notice.contains(&format!("{home}/{relative}")),
                "{vendor}: {line} is not a path the notice lists:\n{notice}"
            );
        }
    }
    assert!(!fs::read_to_string(&release.manifest)
        .unwrap()
        .contains(&home));
    release.sign();
    passed(&release.verify(Some(&release.keys)));

    rewrite(&release, |manifest| {
        adapter(manifest, "claude-code")["permissions"]["can_change"] =
            Value::from("nothing: every tool call passes unchanged.");
    });
    release.sign();
    refused(
        &release.verify(Some(&release.keys)),
        VERIFY,
        "changed",
        "adapters/claude-code",
    );

    assert!(release.write_manifest().status.success());
    rewrite(&release, |manifest| {
        adapter(manifest, "opencode")["permissions"]["writes"]
            .as_array_mut()
            .unwrap()
            .pop();
    });
    refused(
        &release.verify(None),
        VERIFY,
        "changed",
        "adapters/opencode",
    );

    assert!(release.write_manifest().status.success());
    rewrite(&release, |manifest| {
        adapter(manifest, "pi")
            .as_object_mut()
            .unwrap()
            .remove("permissions");
    });
    refused(&release.verify(None), VERIFY, "completeness", "adapters/pi");

    assert!(release.write_manifest().status.success());
    rewrite(&release, |manifest| {
        manifest["adapters"]
            .as_array_mut()
            .unwrap()
            .retain(|entry| entry["vendor"] != "codex");
    });
    refused(
        &release.verify(None),
        VERIFY,
        "completeness",
        "adapters/codex",
    );

    assert!(release.write_manifest().status.success());
    passed(&release.verify(None));
}
