use super::*;

fn bundles(bytes: &[u8]) -> Value {
    let value: Value = serde_json::from_slice(bytes).expect("the edit keeps valid JSON");
    value["dsh"]["profile"]["bundles"].clone()
}

/// `value` without ARC's selection and the containers that held only it.
fn without_arc(bytes: &[u8]) -> Value {
    let mut value: Value = serde_json::from_slice(bytes).unwrap();
    let list = value["dsh"]["profile"]["bundles"].as_array_mut().unwrap();
    list.retain(|item| item != &json!(NAME));
    value
}

fn pretty(value: &Value) -> Vec<u8> {
    let mut bytes = serde_json::to_vec_pretty(value).unwrap();
    bytes.push(b'\n');
    bytes
}

/// User manifests in shapes the canonical encoder would rewrite: unsorted
/// keys, tabs, CRLF, compact text, number and escape lexemes, duplicate
/// keys, and every missing or empty container level.
fn user_manifests() -> Vec<Vec<u8>> {
    let mut cases: Vec<Vec<u8>> = [
        &b"{}"[..],
        b"{ }\n",
        b"{\"name\":\"p\",\"size\":1.50,\"t\":\"\\u00e9\"}",
        b"{\r\n\t\"dsh\": {}\r\n}\r\n",
        b"{\"dsh\":{ }}",
        b"{\"dsh\":{\"other\":true}}",
        b"{\"dsh\":{\"profile\":{}}}",
        b"{\"dsh\":{\"profile\":{ \"x\": [1, 2] }}}",
        b"{\"dsh\":{\"profile\":{\"bundles\":[]}}}",
        b"{\"dsh\":{\"profile\":{\"bundles\":[ ]}}}",
        b"{\"dsh\": {\"profile\": {\"bundles\": [\"a\"]}}, \"private\": true}",
        b"{\"dsh\":{\"profile\":{\"bundles\":[\"@deepseek-ai/dsh-base\"]}},\"dsh\":{\"profile\":{\"bundles\":[\"b\", \"c\"  ]}}}",
        b"{\n    \"private\": true,\n    \"dsh\": {\n        \"profile\": {\n            \"bundles\": [\n                \"@deepseek-ai/dsh-base\"\n            ]\n        }\n    }\n}\n",
    ]
    .iter()
    .map(|case| case.to_vec())
    .collect();
    // The QA collision case: a nameless user manifest whose content is
    // exactly ARC's created manifest without ARC's selection, both in the
    // canonical encoding and compact.
    let minus = json!({ "private": true, "dsh": { "profile": { "bundles": [BASE] } } });
    cases.push(pretty(&minus));
    cases.push(serde_json::to_vec(&minus).unwrap());
    cases
}

/// ARC's own manifest is created, then deleted while it holds exactly
/// those bytes; once the user edits it, only ARC's selection is cut.
#[test]
fn the_created_manifest_is_deleted_only_while_it_holds_arcs_bytes() {
    let created = install(None, "p").unwrap();
    assert_eq!(created, super::created());
    assert_eq!(bundles(&created), json!([BASE, NAME]));
    assert_eq!(uninstall(&created).unwrap(), None);
    let edited = String::from_utf8(created.clone())
        .unwrap()
        .replace(
            "\"arc-dsh-bundle\"",
            "\"arc-dsh-bundle\",\n        \"mine\"",
        )
        .into_bytes();
    let kept = uninstall(&edited)
        .unwrap()
        .expect("the user's edit keeps the file");
    assert_eq!(bundles(&kept), json!([BASE, "mine"]));
}

/// Every user manifest gets ARC's selection appended and nothing else
/// changed, never becomes ARC's created bytes (so uninstall keeps the
/// file), and comes back byte for byte.
#[test]
fn a_user_manifest_is_spliced_and_restored_byte_for_byte() {
    for before in user_manifests() {
        let shown = String::from_utf8_lossy(&before).into_owned();
        let installed = install(Some(&before), "p").unwrap();
        let mut expected: Value = serde_json::from_slice(&before).unwrap();
        let mut selected = expected["dsh"]["profile"]["bundles"]
            .as_array()
            .cloned()
            .unwrap_or_default();
        selected.push(json!(NAME));
        assert_eq!(bundles(&installed), json!(selected), "{shown}");
        let installed_value: Value = serde_json::from_slice(&installed).unwrap();
        for (key, value) in installed_value.as_object().unwrap() {
            if key != "dsh" {
                assert_eq!(&expected[key], value, "{shown}");
            }
        }
        if expected["dsh"]["profile"]["bundles"].is_array() {
            assert_eq!(without_arc(&installed), expected, "{shown}");
        } else {
            expected["dsh"]["profile"]["bundles"] = json!([]);
            assert_eq!(without_arc(&installed), expected, "{shown}");
        }
        assert_ne!(installed, super::created(), "{shown}");
        assert_eq!(uninstall(&installed).unwrap(), Some(before), "{shown}");
    }
}

/// An element the user added after ARC's survives the uninstall, which
/// cuts only ARC's element and its separator.
#[test]
fn a_later_user_edit_keeps_everything_but_arcs_selection() {
    let before = b"{\"dsh\":{\"profile\":{\"bundles\":[\"a\"]}}}".to_vec();
    let installed = String::from_utf8(install(Some(&before), "p").unwrap()).unwrap();
    let edited = installed.replace("\"arc-dsh-bundle\"", "\"arc-dsh-bundle\",\"z\"");
    let restored = uninstall(edited.as_bytes()).unwrap().unwrap();
    assert_eq!(
        restored,
        b"{\"dsh\":{\"profile\":{\"bundles\":[\"a\",\"z\"]}}}".to_vec()
    );
    let first = installed.replace("[\"a\", \"arc-dsh-bundle\"]", "[\"arc-dsh-bundle\", \"a\"]");
    let restored = uninstall(first.as_bytes()).unwrap().unwrap();
    assert_eq!(restored, before);
    // No selection: nothing to cut.
    assert_eq!(uninstall(&before).unwrap(), Some(before.clone()));
}

/// A manifest that already selects ARC, is not an object, or holds a
/// non-object level or non-list selection is refused; nothing is written.
#[test]
fn foreign_or_already_selected_manifests_are_refused() {
    let selected = b"{\"dsh\":{\"profile\":{\"bundles\":[\"arc-dsh-bundle\"]}}}";
    let error = install(Some(selected), "/h/.dsh/profiles/arc/package.json").unwrap_err();
    assert!(error.starts_with("PLUGINS_INSTALL_PRESENT\n"), "{error}");
    assert!(
        error.contains("/h/.dsh/profiles/arc/package.json"),
        "{error}"
    );
    assert!(error.ends_with("Nothing was written."), "{error}");
    for (bytes, needle) in [
        (&b"[]"[..], "not one valid JSON object"),
        (b"{nope", "not one valid JSON object"),
        (b"{\"dsh\":[]}", "dsh that is not an object"),
        (
            b"{\"dsh\":{\"profile\":1}}",
            "dsh.profile that is not an object",
        ),
        (
            b"{\"dsh\":{\"profile\":{\"bundles\":{}}}}",
            "dsh.profile.bundles that is not a list",
        ),
    ] {
        let error = install(Some(bytes), "p").unwrap_err();
        assert!(error.contains(needle), "{error}");
    }
    // A manifest whose levels are not ARC's shape uninstalls unchanged.
    let foreign = b"{\"dsh\":{\"profile\":{\"bundles\":{\"x\":1}}}}";
    assert_eq!(uninstall(foreign).unwrap(), Some(foreign.to_vec()));
}
