//! Unit tests for Lane A's formats: each `validate` rejects a key outside
//! the documented allowed set, and the Claude Code settings edit removes a
//! settings file only when ARC created it at install.
use super::super::{antigravity, qwen_code, registry::PackageFormat};
use super::{register, unregister, Format, MARKETPLACE_FILE, PLUGIN_FILE};
use serde_json::Value;

/// `format`'s generated files with `key` added to the JSON object at `path`.
fn with_key(format: &dyn PackageFormat, path: &str, key: &str) -> Vec<(String, Vec<u8>)> {
    let mut files = format.files().unwrap();
    format
        .validate(&files)
        .expect("the generated package is valid");
    let file = files.iter_mut().find(|(name, _)| name == path).unwrap();
    let mut value: Value = serde_json::from_slice(&file.1).unwrap();
    value
        .as_object_mut()
        .unwrap()
        .insert(key.into(), Value::Bool(true));
    file.1 = serde_json::to_vec_pretty(&value).unwrap();
    files
}

fn assert_rejects(format: &dyn PackageFormat, path: &str, key: &str) {
    let files = with_key(format, path, key);
    let error = format.validate(&files).unwrap_err().to_string();
    assert!(error.contains("PLUGINS_PACKAGE_INVALID"), "{error}");
    assert!(error.contains(key), "{error}");
}

#[test]
fn validate_rejects_an_undocumented_key_in_every_lane_a_manifest() {
    assert_rejects(&Format, PLUGIN_FILE, "arcPolicy");
    assert_rejects(&Format, MARKETPLACE_FILE, "arcPolicy");
    // A documented key ARC does not write is still outside ARC's own set.
    assert_rejects(&Format, PLUGIN_FILE, "defaultEnabled");
    assert_rejects(&qwen_code::Format, qwen_code::MANIFEST, "hooks");
    assert_rejects(&antigravity::Format, antigravity::MANIFEST, "arcPolicy");
}

const SOURCE: &str = r#"{"source": {"source": "directory", "path": "/h/.claude/arc-marketplace"}}"#;

#[test]
fn a_user_settings_file_holding_only_an_empty_object_is_restored_not_removed() {
    for original in [&b"{\n}\n"[..], b"{}", b"{\n}", b"{\"model\":\"opus\"}\n"] {
        let installed = register(Some(original), SOURCE).unwrap();
        assert_eq!(
            unregister(&installed, SOURCE).unwrap().as_deref(),
            Some(original),
            "{}",
            String::from_utf8_lossy(original)
        );
    }
}

#[test]
fn a_settings_file_arc_created_is_removed_and_an_edited_one_is_kept() {
    let created = register(None, SOURCE).unwrap();
    let value: Value = serde_json::from_slice(&created).unwrap();
    assert_eq!(value["enabledPlugins"]["arc@arc-local"], true);
    assert_eq!(unregister(&created, SOURCE).unwrap(), None);
    // The user added a member after the install: the file stays, without
    // ARC's entries.
    let edited = String::from_utf8(created)
        .unwrap()
        .replacen('{', "{\"model\": \"opus\",", 1);
    let kept = unregister(edited.as_bytes(), SOURCE).unwrap().unwrap();
    let kept: Value = serde_json::from_slice(&kept).unwrap();
    assert_eq!(kept["model"], "opus");
    assert_eq!(kept["enabledPlugins"], serde_json::json!({}));
    assert_eq!(kept["extraKnownMarketplaces"], serde_json::json!({}));
}
