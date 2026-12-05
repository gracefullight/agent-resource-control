//! VND-003 item 2 and VND-016 item 1 over a user's own Codex personal
//! marketplace (QA blocker 1 of cycle `phase-2-packages-sdk`): built
//! `arcctl plugins install codex` adds only ARC's entry to an existing
//! `~/.agents/plugins/marketplace.json`, a signed update leaves it
//! untouched, and `arcctl plugins uninstall codex` restores the user's
//! exact bytes and never deletes the file, even when it held nothing but
//! what ARC itself would create around its entry.
use super::support::Fixture;
use crate::validator;
use serde_json::Value;
use std::fs;

/// A user's file in a layout serde_json would not write: compact, with
/// the same name and empty plugin list ARC creates (the deletion case), and
/// pretty with another plugin, an escaped string and a number lexeme.
const USERS: [&[u8]; 2] = [
    b"{\"name\":\"local-personal\",\"plugins\":[]}",
    b"{\n    \"plugins\": [ {\"name\": \"mine\", \"weight\": 1.50} ],\n    \"name\": \"local-personal\",\n    \"interface\": {\"displayName\": \"Mine \\\"[x]\\\"\"}\n}\r\n",
];

#[test]
fn vnd_016_a_user_codex_marketplace_is_restored_byte_for_byte() {
    let fixture = Fixture::with_marketplace(Some(USERS[0]));
    let package = fixture.updated("next");
    for (index, user) in USERS.iter().enumerate() {
        if index > 0 {
            fixture.seed_marketplace(user);
            let output = fixture.arcctl(&["plugins", "install", "codex", "--scope", "user"]);
            assert!(output.status.success(), "{output:?}");
        }
        let before = validator::tree(&fixture.daemon.home.join(".agents"));
        let installed = fs::read(fixture.marketplace()).unwrap();
        let value: Value = serde_json::from_slice(&installed).unwrap();
        let original: Value = serde_json::from_slice(user).unwrap();
        let plugins = value["plugins"].as_array().unwrap();
        assert_eq!(plugins[0]["name"], "arc", "{value}");
        assert_eq!(plugins[0]["source"]["path"], "./.codex/plugins/arc");
        assert_eq!(plugins[1..], original["plugins"].as_array().unwrap()[..]);
        assert_eq!(value["name"], original["name"]);
        assert_eq!(value["interface"], original["interface"]);

        let output = fixture.update(&package);
        assert!(output.status.success(), "{output:?}");
        assert!(
            validator::tree(&fixture.daemon.home.join(".agents")) == before,
            "an update changed the marketplace"
        );

        let output = fixture.arcctl(&["plugins", "uninstall", "codex", "--scope", "user"]);
        assert!(output.status.success(), "{output:?}");
        assert_eq!(
            fs::read(fixture.marketplace()).unwrap(),
            user.to_vec(),
            "case {index}: the user's marketplace bytes were not restored"
        );
        assert!(!fixture.daemon.home.join(".codex").exists());
    }
}
