//! Failure-only diagnostics for the Lane B rig: every `arcctl exec` child's
//! stderr (kept in the fixture directory) and the live traffic rows, printed
//! only while a test panics, plus one wall-clock timeline (ms since the epoch)
//! that lines up each launch's spawn, the daemon's committed lifecycle and
//! Traffic stamps, each stub start (its `go/<pid>` FIFO) and the Meter hook's
//! passes (job-tree samples and attribution scans). Nothing here is asserted.
use std::{
    cell::RefCell,
    fs::{self, File},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{SystemTime, UNIX_EPOCH},
};

const LIVE_TRAFFIC: &str = "SELECT t.job_id,t.state,j.state AS job_state,l.observer_pid,
       (SELECT group_concat(d.decision||':'||d.reason_code,',') FROM policy_decisions d
         WHERE d.job_id=t.job_id) AS decisions
     FROM traffic_entries t LEFT JOIN jobs j ON j.id=t.job_id
     LEFT JOIN job_lifecycle l ON l.job_id=t.job_id
     WHERE t.state<>'COMPLETED' OR j.state='LAUNCHING' ORDER BY t.rowid";

const LIFECYCLE: &str = "SELECT l.observer_pid AS observer,j.state,t.state AS traffic,
       l.registered_at_ms AS registered,l.launch_claimed_at_ms AS claimed,
       t.queued_at_ms AS queued,t.granted_at_ms AS granted,l.child_pid AS child,l.outcome_kind AS outcome,
       l.spawn_reason,l.os_code,
       (SELECT group_concat(d.decision||':'||d.reason_code||'@'||d.created_at,',')
         FROM policy_decisions d WHERE d.job_id=j.id) AS decisions
     FROM jobs j JOIN job_lifecycle l ON l.job_id=j.id
     LEFT JOIN traffic_entries t ON t.job_id=j.id ORDER BY l.registered_at_ms";

const TREE_PASSES: &str = "SELECT CAST(timestamp_ns AS INTEGER)/1000000 AS ms,count(*) AS jobs
     FROM resource_samples WHERE job_id IS NOT NULL GROUP BY 1 ORDER BY 1";

const SCANS: &str = "SELECT seq,start_ms,end_ms,status FROM attribution_intervals ORDER BY seq";

#[derive(Default)]
pub struct Stderrs(RefCell<Vec<(String, PathBuf, u128)>>);

fn wall_ms() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_millis())
}

impl Stderrs {
    /// A fresh fixture-owned stderr file for the next `arcctl` child, taken
    /// immediately before its spawn (the recorded spawn time).
    pub fn file(&self, root: &Path) -> (usize, File) {
        let mut files = self.0.borrow_mut();
        let index = files.len();
        let path = root.join(format!("arcctl-{index}.stderr"));
        let file = File::create(&path).unwrap();
        files.push((String::new(), path, wall_ms()));
        (index, file)
    }

    pub fn name(&self, index: usize, label: String) {
        self.0.borrow_mut()[index].0 = label;
    }

    /// Whether the child has written anything to its stderr yet.
    pub fn noticed(&self, index: usize) -> bool {
        let files = self.0.borrow();
        fs::metadata(&files[index].1).is_ok_and(|meta| meta.len() > 0)
    }

    /// Print the captured stderr, live traffic rows and the timeline if the
    /// test panics. Never panics itself: it runs while the rig unwinds.
    pub fn report(&self, database: &Path, root: &Path) {
        if !std::thread::panicking() {
            return;
        }
        for (label, path, spawned) in self.0.borrow().iter() {
            let text = fs::read_to_string(path).unwrap_or_default();
            eprintln!("{label} spawned@{spawned} stderr: {text}");
        }
        eprintln!("live traffic rows: {}", query(database, LIVE_TRAFFIC));
        eprintln!("timeline lifecycle (ms): {}", query(database, LIFECYCLE));
        eprintln!(
            "timeline job-tree passes (ms): {}",
            query(database, TREE_PASSES)
        );
        let store = database
            .parent()
            .zip(database.file_name())
            .map(|(parent, name)| {
                let name = name.to_string_lossy();
                parent
                    .join(format!(".{name}.attribution"))
                    .join("intervals.sqlite3")
            });
        if let Some(store) = store {
            eprintln!("timeline attribution scans (ms): {}", query(&store, SCANS));
        }
        let mut stubs: Vec<_> = fs::read_dir(root.join("go"))
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|entry| {
                let created = entry.metadata().ok()?.created().ok()?;
                let ms = created.duration_since(UNIX_EPOCH).ok()?.as_millis();
                Some((ms, entry.file_name().to_string_lossy().into_owned()))
            })
            .collect();
        stubs.sort();
        eprintln!("timeline stub starts (ms, stub pid): {stubs:?}");
    }
}

fn query(database: &Path, sql: &str) -> String {
    match Command::new("/usr/bin/sqlite3")
        .env_clear()
        .args(["-readonly", "-json", "-cmd", ".timeout 10000"])
        .arg(database)
        .arg(sql)
        .stdin(Stdio::null())
        .output()
    {
        Ok(rows) => format!(
            "{}{}",
            String::from_utf8_lossy(&rows.stdout),
            String::from_utf8_lossy(&rows.stderr)
        ),
        Err(error) => error.to_string(),
    }
}
