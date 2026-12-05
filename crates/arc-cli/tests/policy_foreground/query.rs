//! One persistent read-only `/usr/bin/sqlite3 -json` reader per rig, so a
//! poll of observed rows is one statement on an open connection instead of
//! one process spawn (the fixture's `PolicyDaemon::rows`): the same SQL, the
//! same flags (`-readonly`, `.timeout 10000`) and the same JSON rows, plus
//! `-bail`, so a failing statement ends the reader and the next read panics
//! with its stderr. Each statement is its own autocommit read, so it sees
//! every row the daemon committed before it.
//!
//! A sentinel row ends each reply. A reply line is read with a 60 s
//! diagnostic watchdog; the reader (cleared environment, stdin and stdout
//! piped to this rig only, stderr to a file) is killed and reaped on drop.
use serde_json::Value;
use std::{
    fs,
    io::{BufRead, BufReader, Write},
    path::{Path, PathBuf},
    process::{Child, ChildStdin, Command, Stdio},
    sync::mpsc::{self, Receiver, RecvTimeoutError},
    time::{Duration, Instant},
};

const END: &str = "arc_rig_end";

pub struct Query {
    child: Child,
    stdin: ChildStdin,
    lines: Receiver<String>,
    stderr: PathBuf,
}

impl Query {
    pub fn open(database: &Path, stderr: PathBuf) -> Self {
        let mut child = Command::new("/usr/bin/sqlite3")
            .env_clear()
            .args(["-readonly", "-bail", "-json", "-cmd", ".timeout 10000"])
            .arg(database)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(fs::File::create(&stderr).unwrap())
            .spawn()
            .unwrap();
        let stdin = child.stdin.take().unwrap();
        let stdout = BufReader::new(child.stdout.take().unwrap());
        let (send, lines) = mpsc::channel();
        std::thread::spawn(move || {
            for line in stdout.lines().map_while(Result::ok) {
                if send.send(line).is_err() {
                    return;
                }
            }
        });
        Self {
            child,
            stdin,
            lines,
            stderr,
        }
    }

    /// The rows of one read-only statement.
    pub fn rows(&mut self, sql: &str) -> Vec<Value> {
        let sql = sql.trim().trim_end_matches(';');
        writeln!(self.stdin, "{sql};\nSELECT 1 AS {END};").unwrap_or_else(|error| {
            panic!("sqlite3 reader closed ({error}): {}", self.error());
        });
        self.stdin.flush().unwrap();
        let mut reply = String::new();
        loop {
            let line = match self.lines.recv_timeout(Duration::from_secs(60)) {
                Ok(line) => line,
                Err(RecvTimeoutError::Timeout) => {
                    panic!("watchdog: no sqlite3 reply within 60 s to {sql}")
                }
                Err(RecvTimeoutError::Disconnected) => {
                    panic!("sqlite3 reader ended on {sql}: {}", self.error())
                }
            };
            if line == format!("[{{\"{END}\":1}}]") {
                break;
            }
            reply.push_str(&line);
        }
        if reply.is_empty() {
            Vec::new()
        } else {
            serde_json::from_str(&reply).unwrap_or_else(|error| panic!("{error}: {reply}"))
        }
    }

    fn error(&self) -> String {
        fs::read_to_string(&self.stderr).unwrap_or_default()
    }
}

impl Drop for Query {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Poll observed state until `done` holds, as `policy_daemon::eventually`
/// does (60 s diagnostic watchdog naming `what` and the last observation),
/// on a 5 ms grid so each wait ends within one query of the row appearing.
/// Never a fixed sleep budget.
pub fn eventually<T: std::fmt::Debug>(
    what: &str,
    mut observe: impl FnMut() -> T,
    done: impl Fn(&T) -> bool,
) -> T {
    let deadline = Instant::now() + Duration::from_secs(60);
    loop {
        let value = observe();
        if done(&value) {
            return value;
        }
        assert!(
            Instant::now() < deadline,
            "watchdog: {what} not observed within 60 s; last: {value:?}"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
}
