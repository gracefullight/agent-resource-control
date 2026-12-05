//! Vendor sessions for the Lane A named tests (macOS): each is a launching
//! shell that runs the offline Chromium-like stub of `sweep_browsers/lab.rs`
//! through built `arcctl launch <vendor> -- <stub> --user-data-dir=<dir>`
//! (the Managed Launcher: the job carries the declared vendor and a fresh
//! session key) and then stays alive until the test ends it, so the birth
//! records that shell as the owner session. The installed hooks' route
//! (`hook-exec`) accepts only its fixed literal commands (`cargo build`,
//! ...), so no browser profile is ever born through it.
//! Read-only sqlite3 views of the leases and their audit rows; one direct
//! write ([`Rig::reuse_pid`]) is made only while the daemon is down.
use crate::{
    child_watchdog,
    lab::{Lab, PROFILE_FILES},
    native,
};
use serde_json::Value;
use std::{
    io::{BufRead, BufReader},
    path::Path,
    process::{Command, Stdio},
};

/// A live vendor session: its launching shell, which ran one managed stub
/// and waits for its standard input to close.
pub struct Session {
    shell: native::OwnedChild,
    pub digest: String,
}

impl Session {
    /// End the session and reap its shell, so it is no longer a process.
    pub fn end(mut self) {
        drop(self.shell.child.stdin.take());
        child_watchdog::wait_child(&mut self.shell.child, "vendor session shell").unwrap();
    }

    pub fn pid(&self) -> u32 {
        self.shell.child.id()
    }
}

pub struct Rig {
    pub lab: Lab,
}

impl Rig {
    pub fn new(lab: Lab) -> Self {
        Self { lab }
    }

    /// A `vendor` session runs the stub on `profile` through `arcctl launch`
    /// and stays alive; its session key is read from the recorded birth.
    pub fn session(&self, vendor: &'static str, profile: &Path) -> Session {
        let d = &self.lab.daemon;
        let before = self.browser_births(profile);
        let mut command = Command::new("/bin/sh");
        command
            .env_clear()
            .env("HOME", &d.home)
            .env("PATH", &d.path)
            .env(arc_core::ARC_SOCKET_PATH, &d.fixture.socket)
            .env(arc_core::ARC_DB_PATH, &d.fixture.database)
            .current_dir(&d.home)
            .args([
                "-c",
                r#"e="$HOME/.launch-$1.err"
"$0" launch "$1" -- "$2" "$3" </dev/null >/dev/null 2>"$e" \
  || { printf 'failed: %s\n' "$(tr '\n' ' ' < "$e")"; exit 1; }
rm -f "$e"; echo ready; read _"#,
            ])
            .arg(env!("CARGO_BIN_EXE_arcctl"))
            .arg(vendor)
            .arg(&self.lab.stub)
            .arg(Lab::profile_arg(profile))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        crate::instrumentation::forward(&mut command);
        let mut shell = native::OwnedChild::new(command.spawn().unwrap());
        let stdout = shell.child.stdout.take().unwrap();
        let mut line = String::new();
        BufReader::new(stdout).read_line(&mut line).unwrap();
        assert_eq!(line.trim(), "ready", "{vendor} session ran the stub");
        let births = self.browser_births(profile);
        assert_eq!(births.len(), before.len() + 1, "{births:?}");
        let newest = births.last().unwrap();
        assert_eq!(newest["vendor"], vendor, "{newest}");
        assert_eq!(newest["source"], "launch", "{newest}");
        let digest = newest["session_key"].as_str().unwrap().to_owned();
        Session { shell, digest }
    }

    /// The browser births of a profile path, oldest first, with the vendor
    /// recorded on each birth's job.
    pub fn browser_births(&self, profile: &Path) -> Vec<Value> {
        self.lab.query(&format!(
            "SELECT b.session_key,b.source,COALESCE(j.vendor_codex,j.vendor,j.vendor_ext) AS vendor
             FROM resource_births b JOIN resource_objects r ON r.id=b.resource_id
             JOIN jobs j ON j.id=b.job_id
             WHERE b.sweep_kind='browser' AND r.canonical_path='{}' ORDER BY b.observed_at,b.rowid",
            profile.display()
        ))
    }

    /// The one `resource_objects` id of a profile path (asserting one row).
    pub fn resource(&self, profile: &Path) -> String {
        let rows = self.lab.query(&format!(
            "SELECT id FROM resource_objects WHERE resource_type='browser_profile'
             AND canonical_path='{}'",
            profile.display()
        ));
        assert_eq!(rows.len(), 1, "one resource row: {rows:?}");
        rows[0]["id"].as_str().unwrap().to_owned()
    }

    /// `{holder: state}` of the resource's birth leases.
    pub fn leases(&self, resource: &str) -> Vec<(String, String)> {
        self.lab
            .query(&format!(
                "SELECT process_identity AS holder,state FROM resource_leases
                 WHERE resource_id='{resource}' ORDER BY acquired_at,id"
            ))
            .into_iter()
            .map(|r| {
                (
                    r["holder"].as_str().unwrap().to_owned(),
                    r["state"].as_str().unwrap().to_owned(),
                )
            })
            .collect()
    }

    pub fn lease_state(&self, resource: &str, session: &str) -> String {
        self.leases(resource)
            .into_iter()
            .find(|(holder, _)| holder == session)
            .map(|(_, state)| state)
            .unwrap_or_default()
    }

    /// The `session.closed` lease-release audit rows of a resource.
    pub fn released(&self, resource: &str) -> Vec<Value> {
        self.lab.query(&format!(
            "SELECT json_extract(payload_redacted_json,'$.vendor') AS vendor,
             json_extract(payload_redacted_json,'$.reason') AS reason,
             json_extract(payload_redacted_json,'$.kind') AS kind,
             payload_redacted_json AS payload
             FROM audit_events WHERE event_type='session.closed' AND entity_id='{resource}'
             AND json_extract(payload_redacted_json,'$.lease')='released' ORDER BY rowid"
        ))
    }

    /// The vendor recorded on each birth of the resource, oldest first.
    pub fn birth_vendors(&self, resource: &str) -> Vec<String> {
        self.lab
            .query(&format!(
                "SELECT COALESCE(j.vendor_codex,j.vendor,j.vendor_ext) AS vendor
                 FROM resource_births b JOIN jobs j ON j.id=b.job_id
                 WHERE b.resource_id='{resource}' ORDER BY b.observed_at,b.rowid"
            ))
            .into_iter()
            .map(|r| r["vendor"].as_str().unwrap_or("none").to_owned())
            .collect()
    }

    /// With the daemon down: rewrite the start time recorded for `session`'s
    /// launching shell on `resource`, so its recorded PID (still alive) now
    /// names a process with another start time, as a reused PID does.
    pub fn reuse_pid(&self, resource: &str, session: &Session) {
        let row = self.lab.query(&format!(
            "SELECT rowid AS n,evidence_json AS e FROM resource_births
             WHERE resource_id='{resource}' AND session_key='{}'",
            session.digest
        ));
        assert_eq!(row.len(), 1, "{row:?}");
        let evidence: Vec<String> = serde_json::from_str(row[0]["e"].as_str().unwrap()).unwrap();
        let label = evidence
            .iter()
            .find_map(|e| e.strip_prefix("session "))
            .unwrap();
        let words: Vec<&str> = label.split(' ').collect();
        assert_eq!(words[0], session.pid().to_string(), "{label}");
        let start: u64 = words[1].parse().unwrap();
        let reused: Vec<String> = evidence
            .iter()
            .map(|e| match e.strip_prefix("session ") {
                Some(_) => format!("session {} {} {}", words[0], start + 1, words[2]),
                None => e.clone(),
            })
            .collect();
        let json = serde_json::to_string(&reused).unwrap();
        assert!(!json.contains('\''), "{json}");
        let mut command = Command::new("/usr/bin/sqlite3");
        command
            .env_clear()
            .args(["-cmd", ".timeout 10000"])
            .arg(&self.lab.daemon.fixture.database)
            .arg(format!(
                "UPDATE resource_births SET evidence_json='{json}' WHERE rowid={}",
                row[0]["n"]
            ))
            .stdin(Stdio::null());
        let output = child_watchdog::output(&mut command, "sqlite3 write").unwrap();
        assert!(output.status.success(), "{output:?}");
    }

    /// Every file of a profile is still there, byte for byte as written.
    pub fn intact(profile: &Path) {
        crate::lab::assert_files(profile, &PROFILE_FILES);
        assert_eq!(
            std::fs::read(profile.join("Default/Cookies")).unwrap(),
            b"cookie-db"
        );
    }
}
