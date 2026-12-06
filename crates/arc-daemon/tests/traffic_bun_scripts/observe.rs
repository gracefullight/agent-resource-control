//! In-process reads of the fixture daemon's committed SQLite state, and
//! the case daemon's admission inputs.
use serde_json::{json, Value};
use std::{path::Path, time::Duration};

/// Fixture-only observation of committed daemon state, one JSON object per
/// row (as `sqlite3 -readonly -json` printed it). Each call opens its own
/// read-only connection with a 2 s busy timeout, so it reads the latest
/// committed state and never writes. In process: these reads are polled while
/// real tools run, and a `sqlite3` process per poll cost far more than the read.
pub fn rows(database: &Path, sql: &str) -> Vec<Value> {
    use rusqlite::{types::ValueRef, Connection, OpenFlags};
    let flags = OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX;
    let connection = Connection::open_with_flags(database, flags).unwrap_or_else(|error| {
        panic!("read-only fixture database {}: {error}", database.display())
    });
    connection
        .busy_timeout(Duration::from_millis(2000))
        .unwrap();
    let mut statement = connection
        .prepare(sql)
        .unwrap_or_else(|error| panic!("fixture read {sql}: {error}"));
    let names: Vec<String> = statement.column_names().map(str::to_owned).collect();
    let rows = statement
        .query_map([], |row| {
            let mut object = serde_json::Map::with_capacity(names.len());
            for (index, name) in names.iter().enumerate() {
                let value = match row.get_ref(index)? {
                    ValueRef::Null => Value::Null,
                    ValueRef::Integer(value) => json!(value),
                    ValueRef::Real(value) => json!(value),
                    ValueRef::Text(text) => Value::String(
                        std::str::from_utf8(text)
                            .expect("fixture text column is UTF-8")
                            .to_owned(),
                    ),
                    ValueRef::Blob(_) => panic!("fixture read {sql}: unexpected blob in {name}"),
                };
                object.insert(name.clone(), value);
            }
            Ok(Value::Object(object))
        })
        .and_then(|rows| rows.collect::<Result<Vec<_>, _>>());
    rows.unwrap_or_else(|error| panic!("fixture read {sql}: {error}"))
}

/// The highest JSON-safe integer: a disk rate no host reaches.
const UNREACHABLE: u64 = (1 << 53) - 1;

/// The case daemon's admission inputs: the pinned memory-pressure control,
/// and the explicit daemon tuning file (`ARC_POLICY_TUNING_FILE`, DEC-020)
/// with the TRF-012 disk I/O threshold out of reach. Without it the
/// production daemon queues a job for `disk_io_pressure` whenever the host
/// writes faster than the default threshold (a loaded runner does), and a
/// queued run adds ARC notices to the exact stderr a parity case compares.
pub fn admission_inputs(cmd: &mut std::process::Command, root: &Path) {
    let tuning = root.join("tuning.json");
    let limit = json!({
        "disk_io_high_bytes_per_sec": UNREACHABLE,
        "disk_io_normal_bytes_per_sec": UNREACHABLE,
    });
    std::fs::write(&tuning, limit.to_string()).unwrap();
    cmd.env("ARC_PRESSURE_CONTROL", root.join("pressure"))
        .env("ARC_POLICY_TUNING_FILE", tuning);
}
