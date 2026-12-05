use super::*;
use arc_ipc::jobs::usage::Vendor;

type Columns = Vec<(String, String, i64, Option<String>, i64)>;

fn columns(connection: &Connection) -> Columns {
    connection
        .prepare("SELECT name,type,\"notnull\",dflt_value,pk FROM pragma_table_info('jobs') ORDER BY cid")
        .unwrap()
        .query_map([], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?))
        })
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap()
}

fn jobs(connection: &Connection) -> Vec<Vec<Value>> {
    let mut statement = connection
        .prepare("SELECT * FROM jobs ORDER BY rowid")
        .unwrap();
    let count = statement.column_count();
    let rows = statement
        .query_map([], |row| (0..count).map(|i| row.get(i)).collect())
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    rows
}

/// Insert one job whose vendor ids sit in the named columns.
fn insert(connection: &Connection, id: &str, set: &[(&str, &str)]) -> rusqlite::Result<usize> {
    let names: String = set.iter().map(|(column, _)| format!(",{column}")).collect();
    let marks: String = (0..set.len()).map(|n| format!(",?{}", n + 2)).collect();
    connection.execute(
        &format!(
            "INSERT INTO jobs(id,job_class,locality,enforcement,state,created_at{names})
             VALUES(?1,'BUILD','HOST_LOCAL','OBSERVE','NEW',9{marks})"
        ),
        rusqlite::params_from_iter(
            std::iter::once(id).chain(set.iter().map(|(_, vendor)| *vendor)),
        ),
    )
}

/// Migration 0014 is expand-only: from version 13 it adds exactly one
/// nullable column to `jobs`, keeps every earlier object, row and
/// constraint, and the column accepts exactly the eight vendors that no
/// earlier column holds.
#[test]
fn eleven_vendor_upgrade_adds_one_column_and_keeps_every_row() {
    let database = Database::new();
    let mut connection = database.connect();
    migrate(&mut connection, &MIGRATIONS[..13]).unwrap();
    for (id, column, vendor) in [
        ("cur", "vendor", Some("cursor")),
        ("cod", "vendor_codex", Some("codex")),
        ("non", "vendor", None),
    ] {
        let set: Vec<(&str, &str)> = vendor.map(|v| (column, v)).into_iter().collect();
        insert(&connection, id, &set).unwrap();
    }
    let old = snapshot(&connection);
    let old_history = history(&connection);
    let old_columns = columns(&connection);
    let old_jobs = jobs(&connection);
    assert_eq!(old_jobs.len(), 3);

    migrate(&mut connection, &MIGRATIONS[..14]).unwrap();
    let new = snapshot(&connection);
    assert_eq!(&history(&connection)[..13], old_history.as_slice());
    assert_eq!(history(&connection)[13].0, "0014_eleven_vendors");
    assert_eq!(new.witness, 14);
    // Only the definition of `jobs` changed: no object was added or dropped.
    let names = |s: &Snapshot| -> Vec<(String, String)> {
        s.schema
            .iter()
            .map(|o| (o.0.clone(), o.1.clone()))
            .collect()
    };
    assert_eq!(names(&new), names(&old));
    let changed: Vec<_> = new
        .schema
        .iter()
        .filter(|object| !old.schema.contains(object))
        .map(|object| object.1.as_str())
        .collect();
    assert_eq!(changed, ["jobs"]);
    for (name, rows) in &old.tables {
        if name != "schema_migrations" && name != "jobs" {
            let kept = &new.tables.iter().find(|(n, _)| n == name).unwrap().1;
            assert_eq!(kept, rows, "{name} changed");
        }
    }
    // `jobs` gained one trailing nullable column and every row is intact.
    let new_columns = columns(&connection);
    assert_eq!(&new_columns[..old_columns.len()], old_columns.as_slice());
    assert_eq!(
        &new_columns[old_columns.len()..],
        [("vendor_ext".to_owned(), "TEXT".to_owned(), 0, None, 0)]
    );
    let new_jobs = jobs(&connection);
    assert_eq!(new_jobs.len(), old_jobs.len());
    for (before, after) in old_jobs.iter().zip(&new_jobs) {
        assert_eq!(&after[..before.len()], before.as_slice());
        assert_eq!(after[before.len()], Value::Null);
    }
}

#[test]
fn the_new_column_holds_exactly_the_eight_later_vendors() {
    let database = Database::new();
    let mut connection = database.connect();
    migrate(&mut connection, MIGRATIONS).unwrap();
    let mut n = 0;
    let mut id = || {
        n += 1;
        format!("job-{n}")
    };
    // Every catalogue vendor stores in its own column, as the writer routes it.
    for vendor in Vendor::ALL {
        let wire = vendor.as_str();
        let column = match wire {
            "claude-code" | "cursor" => "vendor",
            "codex" => "vendor_codex",
            _ => "vendor_ext",
        };
        assert!(
            insert(&connection, &id(), &[(column, wire)]).is_ok(),
            "{wire}"
        );
        if column == "vendor_ext" {
            // ... and in no other column.
            for other in ["vendor", "vendor_codex"] {
                assert!(
                    insert(&connection, &id(), &[(other, wire)]).is_err(),
                    "{other} {wire}"
                );
            }
        } else {
            assert!(
                insert(&connection, &id(), &[("vendor_ext", wire)]).is_err(),
                "{wire}"
            );
        }
    }
    // Unknown, differently cased, padded and empty ids are rejected.
    for wire in [
        "claude", "Kiro", "KIRO", "kiro ", " kiro", "grok", "none", "",
    ] {
        for column in ["vendor", "vendor_codex", "vendor_ext"] {
            assert!(
                insert(&connection, &id(), &[(column, wire)]).is_err(),
                "{column} {wire:?}"
            );
        }
    }
    // At most one vendor column is set on a row.
    for (a, b) in [
        (("vendor", "cursor"), ("vendor_ext", "kiro")),
        (("vendor_codex", "codex"), ("vendor_ext", "kiro")),
    ] {
        assert!(insert(&connection, &id(), &[a, b]).is_err(), "{a:?} {b:?}");
    }
    let stored: i64 = connection
        .query_row(
            "SELECT count(*) FROM jobs WHERE vendor_ext IS NOT NULL",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(stored, 8);
}
