use super::*;

/// Migration 0013 is expand-only: from version 12 it adds exactly the
/// `adapter_installations` table and its index, keeps every earlier object
/// and row, and its constraints keep a passed review complete and a refused
/// one named.
#[test]
fn adapter_installations_upgrade_is_expand_only_and_constrains_outcomes() {
    let database = Database::new();
    let mut connection = database.connect();
    migrate(&mut connection, &MIGRATIONS[..12]).unwrap();
    let old_history = history(&connection);
    let old = snapshot(&connection);

    migrate(&mut connection, &MIGRATIONS[..13]).unwrap();
    let new = snapshot(&connection);
    assert_eq!(&history(&connection)[..12], old_history.as_slice());
    assert_eq!(history(&connection)[12].0, "0013_adapter_installations");
    assert_eq!(new.witness, 13);
    let added: Vec<_> = new
        .schema
        .iter()
        .filter(|object| !old.schema.contains(object))
        .map(|object| (object.0.as_str(), object.1.as_str()))
        .collect();
    assert_eq!(
        added,
        [
            ("index", "idx_adapter_installations_vendor_time"),
            ("table", "adapter_installations"),
        ]
    );
    for (name, rows) in &old.tables {
        let kept = &new.tables.iter().find(|(n, _)| n == name).unwrap().1;
        if name != "schema_migrations" {
            assert_eq!(kept, rows, "{name} changed");
        }
    }

    let insert =
        |outcome: &str, canonical: Option<&str>, sha: Option<&str>, check: Option<&str>| {
            connection.execute(
                "INSERT INTO adapter_installations(vendor,scope,settings_path,binary_path,
             binary_canonical_path,binary_sha256,outcome,failed_check,recorded_at_ms)
             VALUES('cursor','user','/h/.cursor/hooks.json','/b/arcctl',?1,?2,?3,?4,1)",
                rusqlite::params![canonical, sha, outcome, check],
            )
        };
    let digest = "a".repeat(64);
    assert!(insert("passed", Some("/b/arcctl"), Some(&digest), None).is_ok());
    assert!(insert("refused", None, None, Some("binary_writable")).is_ok());
    for (outcome, canonical, sha, check) in [
        (
            "passed",
            Some("/b/arcctl"),
            Some(digest.as_str()),
            Some("binary_owner"),
        ),
        ("passed", None, Some(digest.as_str()), None),
        ("passed", Some("/b/arcctl"), None, None),
        ("passed", Some("/b/arcctl"), Some("not-hex"), None),
        ("refused", None, None, None),
        ("unknown", None, None, Some("binary_owner")),
    ] {
        assert!(
            insert(outcome, canonical, sha, check).is_err(),
            "{outcome} {canonical:?} {sha:?} {check:?}"
        );
    }
}
