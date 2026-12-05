use super::super::codex;
use super::*;

/// The generated package passes; a hook path, a hook key, ARC's local hook
/// text, an undocumented key, a foreign plugin name or a file outside the
/// layout is refused.
#[test]
fn only_the_hook_free_arc_package_validates() {
    let files = codex::files();
    validate(&files).unwrap();
    let manifest: Value = serde_json::from_slice(&files[0].1).unwrap();
    let with = |key: &str, value: Value| {
        let mut manifest = manifest.clone();
        manifest[key] = value;
        let mut changed = files.clone();
        changed[0].1 = serde_json::to_vec(&manifest).unwrap();
        changed
    };
    let skill = files[1].clone();
    let mut refused = vec![
        with("hooks", json!({})),
        with("apps", json!([])),
        with("extensions", json!({"com.openai": {"hooks": {}}})),
        with("unknown", json!(1)),
        with("name", json!("other")),
        with("version", json!("1.0")),
        vec![
            files[0].clone(),
            ("hooks/hooks.json".into(), b"{}".to_vec()),
        ],
        vec![files[0].clone(), ("README.md".into(), b"x".to_vec())],
        vec![skill.clone()],
    ];
    let mut hook_text = files.clone();
    hook_text[1].1 = [skill.1.as_slice(), b"\n'arcctl' hooks run codex\n"].concat();
    refused.push(hook_text);
    let mut renamed = files.clone();
    renamed[1].0 = "skills/other/SKILL.md".into();
    refused.push(renamed);
    for files in refused {
        let error = validate(&files).unwrap_err().to_string();
        assert!(error.starts_with("PLUGINS_PACKAGE_INVALID\n"), "{error}");
        assert!(error.ends_with("Nothing was written."), "{error}");
    }
}

/// A missing marketplace file is created with ARC's documented entry and
/// removed again; a second `arc` entry and a malformed file are refused.
#[test]
fn the_created_marketplace_round_trips() {
    let path = "./.codex/plugins/arc";
    let created = add_entry(Scope::User, "m", path, None).unwrap();
    let value: Value = serde_json::from_slice(&created).unwrap();
    assert_eq!(value["name"], "local-personal");
    assert_eq!(value["plugins"], json!([entry(path)]));
    assert_eq!(value["plugins"][0]["source"]["source"], "local");
    assert_eq!(
        value["plugins"][0]["policy"]["authentication"],
        "ON_INSTALL"
    );
    assert_eq!(
        remove_entry(Scope::User, "m", path, &created).unwrap(),
        None
    );
    let error = add_entry(Scope::User, "m", path, Some(&created)).unwrap_err();
    assert!(error.starts_with("PLUGINS_INSTALL_PRESENT\n"), "{error}");
    for bad in [&b"[]"[..], b"{\"plugins\": 1}", b"not json", b"{} {}"] {
        assert!(add_entry(Scope::User, "m", path, Some(bad)).is_err());
    }
}

/// A user's own marketplace file, in any layout, keeps every byte: the
/// install adds only ARC's entry and the uninstall restores the exact
/// previous bytes, never deleting the file, even when it held nothing but
/// what ARC would create around its entry (QA blocker 1).
#[test]
fn a_user_marketplace_is_restored_byte_for_byte() {
    let path = "./plugins/arc";
    let users: [&[u8]; 8] = [
        b"{\"name\":\"local-personal\",\"plugins\":[]}",
        b"{\n  \"name\": \"local-repo\",\n  \"plugins\": [ ]\n}\n",
        b"{\"plugins\":[{\"name\":\"other\",\"n\":1.50}],\"name\":\"mine\"}\r\n",
        b"  {\"name\": \"mine\", \"interface\": {\"displayName\": \"[x]{y}\\\"\"},\n\"plugins\":[\n\t{\"name\": \"a\"}, {\"name\": \"b\"}\n]}",
        b"{\"name\":\"no plugins\"}",
        b"{}",
        b"{ }\n",
        b"{\"plugins\":[],\"name\":\"empty first\"}",
    ];
    for user in users {
        let shown = String::from_utf8_lossy(user).into_owned();
        let added = add_entry(Scope::Workspace, "m", path, Some(user)).unwrap();
        let value: Value = serde_json::from_slice(&added).expect(&shown);
        let original: Value = serde_json::from_slice(user).unwrap();
        let listed = value["plugins"].as_array().expect(&shown);
        assert_eq!(listed[0], entry(path), "{shown}");
        let others = original["plugins"].as_array().cloned().unwrap_or_default();
        assert_eq!(listed[1..], others[..], "{shown}");
        for (key, kept) in original.as_object().unwrap() {
            if key != "plugins" {
                assert_eq!(&value[key], kept, "{shown}");
            }
        }
        assert_eq!(
            remove_entry(Scope::Workspace, "m", path, &added).unwrap(),
            Some(user.to_vec()),
            "{shown}"
        );
    }
}

/// A file edited after the install loses only ARC's element; a file
/// without it is left unchanged.
#[test]
fn an_edited_marketplace_loses_only_arcs_entry() {
    let path = "./plugins/arc";
    let ours = serde_json::to_string(&entry(path)).unwrap();
    let pretty = serde_json::to_string_pretty(&entry(path)).unwrap();
    let cases = [
        (
            format!("{{\"plugins\":[{{\"name\":\"a\"}},{ours}, {{\"name\":\"b\"}}]}}"),
            "{\"plugins\":[{\"name\":\"a\"},{\"name\":\"b\"}]}",
        ),
        (
            format!("{{\"plugins\": [{{\"name\":\"a\"}},\n {pretty}\n]}}"),
            "{\"plugins\": [{\"name\":\"a\"}\n]}",
        ),
        (
            format!("{{\"plugins\":[ {pretty} ]}}"),
            "{\"plugins\":[  ]}",
        ),
        (
            "{\"plugins\":[{\"name\":\"a\"}]}".to_owned(),
            "{\"plugins\":[{\"name\":\"a\"}]}",
        ),
    ];
    for (installed, expected) in cases {
        let restored = remove_entry(Scope::Workspace, "m", path, installed.as_bytes()).unwrap();
        assert_eq!(
            String::from_utf8(restored.unwrap()).unwrap(),
            expected,
            "{installed}"
        );
    }
    assert!(remove_entry(Scope::Workspace, "m", path, b"not json").is_err());
}

/// The documented locations: `~/.codex/plugins/arc` with the personal
/// marketplace, `$REPO/plugins/arc` with the repo marketplace.
#[test]
fn install_roots_and_marketplaces_are_the_documented_paths() {
    let workspace = Path::new("/w");
    let root = install_root(Scope::Workspace, Some(workspace)).unwrap();
    assert_eq!(root, Path::new("/w/plugins/arc"));
    let edits = settings(Scope::Workspace, Some(workspace), &root).unwrap();
    assert_eq!(edits.len(), 1);
    assert_eq!(
        edits[0].path,
        Path::new("/w/.agents/plugins/marketplace.json")
    );
    let bytes = (edits[0].install)(None).unwrap();
    let value: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(value["plugins"][0]["source"]["path"], "./plugins/arc");
    assert_eq!((edits[0].uninstall)(&bytes).unwrap(), None);
    assert!(settings(Scope::Workspace, Some(workspace), Path::new("/elsewhere")).is_err());
    assert!(install_root(Scope::Workspace, None).is_err());
    assert!(notice().unwrap().command.is_none());
    assert!(preflight(Scope::User, None).is_ok());
}
