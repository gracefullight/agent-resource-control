//! The owned-resource scenarios on the suite's daemon: AT-SWP-02 and 14
//! (Process Reaper, the `sweep_processes` lab), AT-SWP-06, 07 and 09
//! (Worktree Janitor, the `sweep_worktrees` rig), each with an eligible
//! decoy of its kind. The browser scenarios are in `browsers.rs`.
use crate::{
    ledger::Identity,
    process_lab::{self, OlderAgent, Orphan},
    rig::{self, Rig},
    suite::Kept,
};
use serde_json::{json, Value};
use std::{fs, path::PathBuf};

pub struct Processes {
    /// AT-SWP-02: an older-version agent and its child on an open session.
    older: OlderAgent,
    /// AT-SWP-14: the recorded start time no longer matches the process.
    recycled: Orphan,
    /// AT-SWP-14: the recorded executable identity no longer matches.
    relinked: Orphan,
    /// Eligible: a PROVEN orphan of a closed session, past its grace.
    decoy: Orphan,
}

pub fn processes(lab: &process_lab::Lab) -> Processes {
    // First, while no other managed child exists: both children of the
    // older agent are registered before its executable is replaced.
    let older = lab.older_agent("older");
    process_lab::until_or(
        "the older agent's two children registered",
        || {
            (lab.sql(
                "SELECT count(*) FROM resource_objects WHERE resource_type='MANAGED_PROCESS'
                 AND ownership_level='PROVEN' AND state='TRACKED'",
            ) == "2")
                .then_some(())
        },
        || lab.sql("SELECT resource_identity||'|'||state FROM resource_objects"),
    );
    older.upgrade();
    Processes {
        older,
        recycled: lab.orphan("recycled", "graceful"),
        relinked: lab.orphan("relinked", "graceful"),
        decoy: lab.orphan("decoy", "graceful"),
    }
}

impl Processes {
    /// AT-SWP-14's record changes (the PID now names another process): an
    /// older recorded start time, and another recorded executable identity.
    pub fn misidentify(&self, lab: &process_lab::Lab) {
        let pid = self.recycled.burner.pid();
        let start: u64 = self.recycled.burner.identity.start_token.parse().unwrap();
        lab.write(&format!(
            "UPDATE resource_births SET process_start_token='{}' WHERE pid={pid}",
            start - 1_000_000
        ));
        lab.write(&format!(
            "UPDATE resource_objects SET canonical_file_identity='1:1' WHERE id='{}'",
            self.relinked.resource
        ));
    }

    /// Process passes until the one that observes the older agent's two
    /// children: the decoy is terminated, nothing protected is signalled.
    pub fn pass(&self, lab: &process_lab::Lab) {
        let row = |pid: u32| {
            lab.sql(&format!(
                "SELECT state||'|'||protection_reason||'|'||last_activity_evidence FROM gc_operations
                 WHERE ledger_kind_ext='process' AND masked_path LIKE '% · pid {pid}'"
            ))
        };
        let (agent, burner) = (self.older.agent.pid(), self.older.burner.pid());
        process_lab::until_or(
            "a pass observing the older agent's children",
            || {
                lab.run();
                (!row(agent).is_empty() && !row(burner).is_empty()).then_some(())
            },
            || lab.sql("SELECT masked_path||'|'||state FROM gc_operations"),
        );
        assert_eq!(
            row(agent),
            "DISCOVERED|owner session active|managed exec child; older executable version (ranking only)"
        );
        assert_eq!(
            row(burner),
            "DISCOVERED|owner session active|managed exec child"
        );
        for orphan in [&self.recycled, &self.relinked] {
            assert_eq!(lab.ledger(&orphan.resource), "DISCOVERED|identity changed");
        }
        process_lab::ended(&self.decoy.burner);
        assert_eq!(self.decoy.log(), "TERM\n");
        assert_eq!(lab.ledger(&self.decoy.resource), "VERIFIED|");
        self.assert_survived(lab);
    }

    /// Every protected process still runs, unsignalled.
    pub fn assert_survived(&self, lab: &process_lab::Lab) {
        assert!(self.older.agent.alive() && self.older.burner.alive());
        assert!(self.older.log().is_empty(), "AT-SWP-02: no signal");
        for orphan in [&self.recycled, &self.relinked] {
            assert!(orphan.burner.alive() && orphan.log().is_empty());
            assert!(lab.signals(&orphan.resource).is_empty());
        }
    }

    pub fn protected(&self) -> Vec<Identity> {
        [
            &self.older.agent,
            &self.older.burner,
            &self.recycled.burner,
            &self.relinked.burner,
        ]
        .map(|held| Identity::Pid(held.pid()))
        .to_vec()
    }

    pub fn decoys(&self) -> Vec<Identity> {
        vec![Identity::Pid(self.decoy.burner.pid())]
    }
}

pub struct Worktrees {
    /// AT-SWP-06: made by the user with plain `git`, old and dirty.
    mine: PathBuf,
    /// AT-SWP-09: swapped for another directory, for a symlink to the
    /// original tree, and given another session's lease after the claim.
    swapped: PathBuf,
    linked: PathBuf,
    leased: PathBuf,
    /// Eligible: an agent Worktree of an ended job, 9 days inactive.
    decoy: PathBuf,
}

/// The repository (its main worktree, AT-SWP-07: ten years unused) with
/// the Worktrees of AT-SWP-06 and 09 and the decoy.
pub fn worktrees(rig: &Rig, kept: &mut Kept) -> Worktrees {
    let [swapped, linked, leased, decoy] =
        ["agent-d", "agent-e", "agent-l", "agent-decoy"].map(|name| rig.agent_worktree(name));
    let mine = rig.user_worktree("mine");
    rig.dirty(&mine);
    crate::lab::write(&rig.repo.join("target/build.bin"), 128 * 1024);
    crate::lab::age(&rig.repo, 3650);
    rig.age(&mine, 400);
    for worktree in [&swapped, &linked, &leased, &decoy] {
        rig.dirty(worktree);
        rig.age(worktree, 9);
    }
    let admin = rig.repo.join(".git/worktrees");
    kept.add_except("AT-SWP-07 main worktree", &rig.repo, Some(&admin));
    kept.add("AT-SWP-06 user worktree", &mine);
    kept.add("AT-SWP-09 leased worktree", &leased);
    Worktrees {
        mine,
        swapped,
        linked,
        leased,
        decoy,
    }
}

impl Worktrees {
    /// AT-SWP-09: the worktree pass runs to its `worktree-delete` barrier
    /// (after the claim, before revalidation); the swaps happen there; the
    /// release lets the revalidation cancel every changed candidate while
    /// the unchanged decoy is removed.
    pub fn pass_through_path_swap(&self, rig: &Rig, kept: &mut Kept) {
        let run = rig::run_to_barrier(rig);
        let moved = self.swapped.with_file_name("agent-d.moved");
        fs::rename(&self.swapped, &moved).unwrap();
        fs::create_dir(&self.swapped).unwrap();
        fs::write(self.swapped.join("keep.txt"), b"another object").unwrap();
        let original = self.linked.with_file_name("agent-e.moved");
        fs::rename(&self.linked, &original).unwrap();
        std::os::unix::fs::symlink(&original, &self.linked).unwrap();
        rig.sql_write(&format!(
            "INSERT INTO resource_leases(id,resource_id,process_identity,acquired_at,last_heartbeat_at,state)
             SELECT 'session:late',id,'late-session',1,1,'ACTIVE' FROM resource_objects
             WHERE canonical_path='{}'",
            self.leased.display()
        ));
        kept.add("AT-SWP-09 swapped-in directory", &self.swapped);
        kept.add("AT-SWP-09 symlink", &self.linked);
        kept.add("AT-SWP-09 symlink target", &original);
        kept.add("AT-SWP-09 moved original", &moved);
        let barrier = rig.barrier.as_ref().unwrap();
        fs::write(barrier.join("worktree-delete.release"), b"").unwrap();
        let output = run.join().unwrap();
        assert!(output.status.success(), "{output:?}");
        let result: Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(result["result"]["deleted"], json!(1), "{result}");
        assert!(!crate::lab::exists(&self.decoy), "the decoy is removed");
        assert_eq!(rig.entry(&self.decoy)["state"], "VERIFIED");
        for worktree in [&self.swapped, &self.linked] {
            let entry = rig.entry(worktree);
            assert_eq!(entry["state"], "FAILED", "{entry}");
            assert_eq!(entry["protection_reason"], "path changed", "{entry}");
        }
        assert!(fs::symlink_metadata(&self.linked)
            .unwrap()
            .file_type()
            .is_symlink());
        assert_eq!(rig.reason(&self.leased).as_deref(), Some("shared lease"));
        assert!(rig.listed(&self.leased));
        assert_eq!(
            rig.reason(&self.mine).as_deref(),
            Some("ownership_unverified")
        );
        assert!(rig.listed(&self.mine));
        assert_eq!(rig.reason(&rig.repo).as_deref(), Some("main worktree"));
        assert_eq!(rig.entry(&rig.repo)["catalogue_class"], "main worktree");
    }

    pub fn protected(&self, rig: &Rig) -> Vec<Identity> {
        [
            &rig.repo,
            &self.mine,
            &self.swapped,
            &self.linked,
            &self.leased,
        ]
        .map(|path| Identity::Path(path.clone()))
        .to_vec()
    }

    pub fn decoys(&self) -> Vec<Identity> {
        vec![Identity::Path(self.decoy.clone())]
    }
}
