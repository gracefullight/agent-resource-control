//! One admission scenario per class Lane C introduces, through built
//! `arcctl exec` against a real daemon.
//!
//! Both tools are one offline stub, compiled here and named for each tool
//! on the sandbox PATH. It records every start, writes its argv, cwd and
//! complete environment, copies standard input to standard output, writes
//! one line to standard error and exits 7. A holder of the same class runs
//! first and keeps its permit until its standard input closes. While it
//! holds, the waiter is durably queued with zero starts; after release the
//! waiter runs exactly once with unchanged arguments, cwd, environment,
//! streams and exit status, and both permits are released.
use crate::harness::{fields, Harness};
use crate::journey;
use crate::runtime::{child_watchdog, instrumentation};
use std::{
    collections::BTreeMap,
    fs,
    io::{Read, Write},
    os::unix::fs::symlink,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

const STUB: &str = r#"
#include <libgen.h>
#include <stdio.h>
#include <string.h>
#include <unistd.h>
extern char **environ;
static void field(FILE *f, const char *s) { fputs(s, f); fputc(0, f); }
int main(int argc, char **argv) {
  char name[1024], path[4096], tmp[4096], cwd[4096], buf[4096];
  strncpy(name, argv[0], sizeof name - 1);
  name[sizeof name - 1] = 0;
  const char *base = basename(name);
  snprintf(path, sizeof path, "%s/%s.starts", RECORD, base);
  FILE *starts = fopen(path, "a");
  if (!starts) return 90;
  fprintf(starts, "%d\n", (int)getpid());
  fclose(starts);
  snprintf(tmp, sizeof tmp, "%s/%s.report.tmp", RECORD, base);
  FILE *f = fopen(tmp, "w");
  if (!f || !getcwd(cwd, sizeof cwd)) return 91;
  field(f, "cwd");
  field(f, cwd);
  for (int i = 0; i < argc; i++) { field(f, "arg"); field(f, argv[i]); }
  for (char **e = environ; *e; e++) { field(f, "env"); field(f, *e); }
  fclose(f);
  snprintf(path, sizeof path, "%s/%s.report", RECORD, base);
  if (rename(tmp, path)) return 92;
  ssize_t n;
  while ((n = read(0, buf, sizeof buf)) > 0)
    if (write(1, buf, (size_t)n) != n) return 93;
  fputs("stub-stderr\n", stderr);
  return 7;
}
"#;

/// Compile the recording stub with `record` as its record directory.
fn compile(h: &Harness, record: &Path) -> PathBuf {
    let root = h.f.root.join("lane-c-stub");
    fs::create_dir_all(&root).unwrap();
    fs::create_dir_all(record).unwrap();
    let literal = record
        .to_str()
        .unwrap()
        .replace('\\', "\\\\")
        .replace('"', "\\\"");
    let source = root.join("stub.c");
    fs::write(&source, format!("#define RECORD \"{literal}\"\n{STUB}")).unwrap();
    let binary = root.join("stub");
    let mut cc = Command::new("/usr/bin/cc");
    cc.env_clear()
        .env("HOME", &h.s.home)
        .env("PATH", "/usr/bin:/bin")
        .arg("-o")
        .arg(&binary)
        .arg(&source);
    instrumentation::forward(&mut cc);
    let output = child_watchdog::output(&mut cc, "stub compiler").unwrap();
    assert!(output.status.success(), "{output:?}");
    binary
}

/// One started stub's report: cwd, argv and environment.
struct Report {
    cwd: String,
    args: Vec<String>,
    environment: BTreeMap<String, String>,
}
fn report(record: &Path, tool: &str) -> Report {
    let bytes = fs::read(record.join(format!("{tool}.report"))).unwrap();
    let text = String::from_utf8(bytes).unwrap();
    let mut fields = text.split('\0');
    let mut report = Report {
        cwd: String::new(),
        args: Vec::new(),
        environment: BTreeMap::new(),
    };
    while let (Some(kind), Some(value)) = (fields.next(), fields.next()) {
        match kind {
            "cwd" => report.cwd = value.to_owned(),
            "arg" => report.args.push(value.to_owned()),
            "env" => {
                let (key, value) = value.split_once('=').unwrap();
                report.environment.insert(key.to_owned(), value.to_owned());
            }
            other => panic!("unexpected report field {other}"),
        }
    }
    report
}
fn starts(record: &Path, tool: &str) -> usize {
    journey::starts(&record.join(format!("{tool}.starts")))
}

/// `arcctl exec -- argv` with piped streams, owned until reaped.
fn exec(h: &Harness, dir: &Path, argv: &[&str]) -> (child_watchdog::Owned, Command) {
    let mut command = h.s.arcctl(&h.f, dir);
    command
        .arg("exec")
        .arg("--")
        .args(argv)
        .env("LANE_C_PRIVATE", "kept as given")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let child = child_watchdog::Owned::spawn(&mut command).unwrap();
    (child, command)
}
fn drain(stream: Option<impl Read>) -> Vec<u8> {
    let mut bytes = Vec::new();
    stream.unwrap().read_to_end(&mut bytes).unwrap();
    bytes
}

/// The job and permit state of the exec wrapper `observer`.
fn job(db: &rusqlite::Connection, observer: u32) -> (String, String, String) {
    db.query_row(
        "SELECT j.job_class,l.classification_reason,COALESCE(p.state,'') FROM jobs j \
         JOIN job_lifecycle l ON l.job_id=j.id LEFT JOIN permits p ON p.job_id=j.id \
         WHERE l.observer_pid=?1",
        [observer],
        |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
    )
    .unwrap_or_default()
}

pub fn scenario(class: &str, reason: &str, holder: &[&str], waiter: &[&str]) {
    let h = Harness::start();
    let record = h.f.root.join("lane-c-record");
    let stub = compile(&h, &record);
    for tool in [holder[0], waiter[0]] {
        symlink(&stub, h.s.bin.join(tool)).unwrap();
    }
    let dir = h.s.project("admission");
    // Classification of either form starts nothing.
    let command = waiter.join(" ");
    let shown = h.classify(&dir, &command);
    assert_eq!(
        fields(&shown)[..3],
        [class, "HOST_LOCAL", reason],
        "{shown}"
    );
    h.classify(&dir, &holder.join(" "));
    assert_eq!(starts(&record, holder[0]) + starts(&record, waiter[0]), 0);

    let db = journey::database(&h.f);
    let (mut held, _) = exec(&h, &dir, holder);
    let held_pid = held.child.id();
    journey::eventually("the holder runs under its permit", || {
        assert!(held.child.try_wait().unwrap().is_none(), "holder exited");
        record.join(format!("{}.report", holder[0])).exists()
    });
    let holding = job(&db, held_pid);
    assert_eq!((holding.0.as_str(), holding.2.as_str()), (class, "ACTIVE"));

    let (mut queued, command_env) = exec(&h, &dir, waiter);
    let queued_pid = queued.child.id();
    let input = b"lane C input\nsecond line\n";
    queued.child.stdin.take().unwrap().write_all(input).unwrap();
    journey::eventually("the waiter is queued behind the held permit", || {
        journey::queue_state(&db, queued_pid).as_deref() == Some("QUEUED")
    });
    assert_eq!(
        starts(&record, waiter[0]),
        0,
        "started while the permit was held"
    );
    assert!(queued.child.try_wait().unwrap().is_none());
    assert!(held.child.try_wait().unwrap().is_none());
    assert_eq!(job(&db, held_pid).2, "ACTIVE");

    // Release: the holder's standard input closes and it exits.
    drop(held.child.stdin.take());
    assert_eq!(held.wait("holder").unwrap().code(), Some(7));
    let status = queued.wait("waiter").unwrap();
    let stdout = drain(queued.child.stdout.take());
    let stderr = drain(queued.child.stderr.take());
    let detail = format!(
        "{status:?} {} {}",
        String::from_utf8_lossy(&stdout),
        String::from_utf8_lossy(&stderr)
    );
    assert_eq!(status.code(), Some(7), "{detail}");
    assert_eq!(stdout, input, "{detail}");
    // The wrapper's own best-effort queue notice (its wording follows host
    // memory pressure) precedes the child's unchanged stream.
    let own = stderr
        .strip_suffix(b"stub-stderr\n")
        .unwrap_or_else(|| panic!("{detail}"));
    assert!(own.is_empty() || own.starts_with(b"QUEUED\n"), "{detail}");
    assert!(!own.windows(4).any(|w| w == b"stub"), "{detail}");
    assert_eq!(starts(&record, waiter[0]), 1, "{detail}");
    assert_eq!(starts(&record, holder[0]), 1, "{detail}");

    let ran = report(&record, waiter[0]);
    assert_eq!(ran.args, waiter, "{detail}");
    assert_eq!(
        Path::new(&ran.cwd).canonicalize().unwrap(),
        dir.canonicalize().unwrap()
    );
    let mut expected: BTreeMap<String, String> = command_env
        .get_envs()
        .filter_map(|(key, value)| Some((key.to_str()?.to_owned(), value?.to_str()?.to_owned())))
        .collect();
    instrumentation::include_expected(&mut expected);
    let mut actual = ran.environment;
    instrumentation::normalize_actual(&mut actual, &expected);
    assert_eq!(actual, expected);

    journey::eventually("both permits are released", || {
        let active: i64 = db
            .query_row(
                "SELECT COUNT(*) FROM permits WHERE state='ACTIVE'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        active == 0 && job(&db, queued_pid).2 == "RELEASED" && job(&db, held_pid).2 == "RELEASED"
    });
    let ran = job(&db, queued_pid);
    assert_eq!((ran.0.as_str(), ran.1.as_str()), (class, reason));
    drop(db);
    h.finish();
}
