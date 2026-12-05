//! Keep one read-only SQLite session for the observed-state polls. Each
//! query uses its own SQLite snapshot, with no process spawn between polls.
use crate::{child_watchdog, instrumentation, policy_daemon::PolicyDaemon};
use serde_json::Value;
use std::{
    io::{BufRead, BufReader, Write},
    process::{ChildStdin, Command, Stdio},
    sync::mpsc::{self, Receiver},
    thread::{self, JoinHandle},
};

const END: &str = "arc_fixture_rows_end";

pub(super) struct Rows {
    owner: Option<child_watchdog::Owned>,
    input: ChildStdin,
    replies: Receiver<String>,
    reader: Option<JoinHandle<()>>,
}

impl Rows {
    pub(super) fn open(daemon: &PolicyDaemon) -> Self {
        let mut command = Command::new("/usr/bin/sqlite3");
        command
            .env_clear()
            .env("HOME", &daemon.home)
            .env("PATH", &daemon.path)
            .args([
                "-batch",
                "-bail",
                "-readonly",
                "-json",
                "-cmd",
                ".timeout 10000",
            ])
            .arg(daemon.database())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped());
        instrumentation::forward(&mut command);
        let mut owner = child_watchdog::Owned::spawn(&mut command).unwrap();
        let input = owner.child.stdin.take().unwrap();
        let output = owner.child.stdout.take().unwrap();
        let (send, replies) = mpsc::channel();
        let reader = thread::spawn(move || {
            let mut lines = BufReader::new(output).lines();
            let mut response = String::new();
            while let Some(Ok(line)) = lines.next() {
                if line == END {
                    if send.send(std::mem::take(&mut response)).is_err() {
                        break;
                    }
                } else {
                    response.push_str(&line);
                    response.push('\n');
                }
            }
        });
        Self {
            owner: Some(owner),
            input,
            replies,
            reader: Some(reader),
        }
    }

    pub(super) fn read(&mut self, sql: &str) -> Vec<Value> {
        writeln!(self.input, "{sql};\n.print {END}").unwrap();
        let rows = self
            .replies
            .recv_timeout(child_watchdog::WATCHDOG)
            .unwrap_or_else(|error| panic!("read-only fixture query {sql}: {error}"));
        if rows.is_empty() {
            Vec::new()
        } else {
            serde_json::from_str(&rows).unwrap()
        }
    }
}

impl Drop for Rows {
    fn drop(&mut self) {
        drop(self.owner.take());
        self.reader.take().unwrap().join().unwrap();
    }
}
