//! Discovery of one cache pass, off the writer (SRS 12.10, R-020).
//!
//! For each tracked build's directory (scope) whose recorded identity still
//! holds, its direct entries are listed once and each directory is passed
//! to the project catalogue. A catalogued directory is owned only when its
//! creation time lies inside one recorded tracked run in the scope; then its
//! tree is judged by the project inactivity decision with the cache
//! threshold, or, when nothing can have changed it since its last walk, by
//! its recorded inventory without a walk.
use super::store::{Scope, BUILD_TYPE, SHARED_TYPE};
use crate::sweep::{
    internal_limits::Limits,
    project::{
        catalogue::{self, Class},
        identity::{self, GroupIdentity, Node, NodeState},
        inactivity::{self, ProcessActivity, TreeFacts, DAY_MS},
    },
};
use arc_ipc::sweep::{
    owned as reasons,
    project::{
        DEPENDENCY_DAYS, PROTECTION_ACTIVE_PROCESS, PROTECTION_OTHER_FILESYSTEM,
        PROTECTION_PATH_CHANGED, PROTECTION_PROJECT_DATA, PROTECTION_SCAN_INCOMPLETE,
    },
};
use arc_storage::artifact_records::Record;
use std::{
    collections::HashMap,
    fs,
    os::unix::fs::MetadataExt,
    path::Path,
    time::{Instant, SystemTime, UNIX_EPOCH},
};

/// Direct entries of one scope read at most.
const MAX_SCOPE_ENTRIES: usize = 4096;
/// A reused inventory row is walked again after this long.
const REFRESH_MS: u64 = DAY_MS;
/// Allocated bytes charged as one entry of the I/O budget.
pub(super) const BLOCK_BYTES: u64 = 4096;

/// One catalogue directory under a scope, as read now.
#[derive(Debug, Clone)]
pub(super) struct Seen {
    pub(super) path: String,
    pub(super) name: String,
    pub(super) class: Class,
    pub(super) group: GroupIdentity,
    pub(super) created_at_ms: u64,
    /// The tracked job whose run created it; `None` is unowned.
    pub(super) created_by: Option<String>,
    /// Tracked runs in the scope that ended after it existed.
    pub(super) use_count: u64,
    /// The newest mtime of the tree; `None` when not proven.
    pub(super) newest_ms: Option<u64>,
    pub(super) bytes: u64,
    /// When the inventory it was judged from was walked; `None` walked now.
    pub(super) walked_at_ms: Option<u64>,
    pub(super) protection: Option<&'static str>,
}

impl Seen {
    pub(super) fn shared(&self) -> bool {
        self.class == Class::Dependency
    }
    pub(super) fn resource_type(&self) -> &'static str {
        if self.shared() {
            SHARED_TYPE
        } else {
            BUILD_TYPE
        }
    }
    pub(super) fn file_identity(&self) -> String {
        let member = &self.group.members[0];
        format!("{}:{}", member.device, member.inode)
    }
    pub(super) fn resource_identity(&self) -> String {
        format!("{}@{}", self.file_identity(), self.path)
    }
    /// A protection found by the tree itself (`PROTECTED` inventory).
    pub(super) fn tree_protected(&self) -> bool {
        self.protection == Some(reasons::PROTECTION_NOT_REBUILDABLE)
    }
}

#[derive(Debug, Default)]
pub(super) struct Observed {
    pub(super) seen: Vec<Seen>,
    /// Trees walked by this discovery.
    pub(super) walked: u64,
    /// Trees judged from their recorded inventory.
    pub(super) reused: u64,
    /// I/O budget entries charged.
    pub(super) cost: u64,
}

pub(super) struct Input<'a> {
    pub(super) scopes: &'a [Scope],
    pub(super) priors: &'a HashMap<String, Record>,
    pub(super) limits: Limits,
    /// The sweep clock (`ARC_SWEEP_CLOCK_SHIFT_FILE`), for ages.
    pub(super) now_ms: u64,
    /// The wall clock, for inventory freshness.
    pub(super) wall_ms: u64,
    pub(super) home: Option<&'a str>,
    pub(super) deadline: Instant,
}

fn ms(time: SystemTime) -> Option<u64> {
    let since = time.duration_since(UNIX_EPOCH).ok()?;
    u64::try_from(since.as_millis()).ok()
}

fn mtime_ms(metadata: &fs::Metadata) -> u64 {
    let seconds = u64::try_from(metadata.mtime()).unwrap_or(0);
    let nanos = u64::try_from(metadata.mtime_nsec()).unwrap_or(0);
    seconds
        .saturating_mul(1000)
        .saturating_add(nanos / 1_000_000)
}

/// The inactivity a class must show: the cache threshold, and for a shared
/// dependency cache at least the project dependency dormancy.
pub(super) fn threshold_ms(class: Class, limits: &Limits) -> u64 {
    match class {
        Class::BuildOutput => limits.cache_inactivity_ms,
        Class::Dependency => limits
            .cache_inactivity_ms
            .max(DEPENDENCY_DAYS.saturating_mul(DAY_MS)),
    }
}

/// The clock the project decision is given so that its class cutoff
/// (`now - class.days()`) equals `now_ms - threshold_ms`.
pub(super) fn decision_now(class: Class, limits: &Limits, now_ms: u64) -> u64 {
    now_ms
        .saturating_add(class.days().saturating_mul(DAY_MS))
        .saturating_sub(threshold_ms(class, limits))
}

/// The cache kind's phrase for a project protection.
pub(super) fn reason(protection: &'static str) -> &'static str {
    match protection {
        PROTECTION_PROJECT_DATA => reasons::PROTECTION_NOT_REBUILDABLE,
        PROTECTION_ACTIVE_PROCESS => reasons::PROTECTION_LIVE_BUILD,
        other => other,
    }
}

fn node(path: &Path, metadata: &fs::Metadata) -> Option<Node> {
    Some(Node {
        path: path.to_str()?.to_owned(),
        device: metadata.dev(),
        inode: metadata.ino(),
    })
}

/// The scope's direct entries: name and `lstat`.
fn entries(dir: &Path) -> Vec<(String, fs::Metadata)> {
    let Ok(listing) = fs::read_dir(dir) else {
        return Vec::new();
    };
    listing
        .flatten()
        .take(MAX_SCOPE_ENTRIES)
        .filter_map(|entry| {
            let name = entry.file_name().into_string().ok()?;
            let metadata = fs::symlink_metadata(entry.path()).ok()?;
            Some((name, metadata))
        })
        .collect()
}

/// The recorded inventory of `seen`, when nothing can have changed its tree
/// since that walk: same object, no tracked run in the scope since, its
/// own mtime not newer, a complete unprotected walk younger than a day.
fn reusable<'a>(
    input: &Input<'a>,
    scope: &Scope,
    seen: &Seen,
    metadata: &fs::Metadata,
) -> Option<&'a Record> {
    let prior = input.priors.get(&seen.resource_identity())?;
    let at = prior.observed_at_ms;
    (prior.file_identity == seen.file_identity()
        && prior.protection_state != "PROTECTED"
        && prior.newest_mtime_at_ms.is_some()
        && scope.runs.iter().all(|(_, run)| run.ended_ms <= at)
        && mtime_ms(metadata) <= at
        && input.wall_ms.saturating_sub(at) < REFRESH_MS)
        .then_some(prior)
}

/// Judge one owned catalogue directory: from its inventory or a walk.
fn judge(
    input: &Input<'_>,
    activity: &ProcessActivity,
    scope: &Scope,
    seen: &mut Seen,
    metadata: &fs::Metadata,
    observed: &mut Observed,
) {
    let now = decision_now(seen.class, &input.limits, input.now_ms);
    if let Some(prior) = reusable(input, scope, seen, metadata) {
        let newest = prior.newest_mtime_at_ms.unwrap_or_default();
        let tree = TreeFacts {
            newest_mtime_ms: newest,
            complete: true,
            protection: None,
        };
        let protection = inactivity::decide(seen.class, &seen.group, activity, now, None, tree);
        seen.newest_ms = Some(newest);
        seen.bytes = prior.size_bytes;
        seen.walked_at_ms = Some(prior.observed_at_ms);
        seen.protection = protection.map(reason);
        observed.reused += 1;
        observed.cost += 1;
        return;
    }
    let evaluation = inactivity::evaluate(
        seen.class,
        seen.group.clone(),
        activity,
        now,
        input.deadline,
        true,
        None,
    );
    let complete = !matches!(
        evaluation.protection,
        Some(
            PROTECTION_SCAN_INCOMPLETE
                | PROTECTION_OTHER_FILESYSTEM
                | PROTECTION_PATH_CHANGED
                | PROTECTION_PROJECT_DATA
        )
    );
    seen.newest_ms = complete.then_some(evaluation.newest_mtime_ms);
    seen.bytes = evaluation.estimated_bytes;
    seen.protection = evaluation.protection.map(reason);
    observed.walked += 1;
    observed.cost += 1 + evaluation.estimated_bytes / BLOCK_BYTES;
}

/// Read every scope (blocking).
pub(super) fn observe(input: &Input<'_>) -> Observed {
    // The host process scan is read once, and only when a scope has a
    // catalogue directory to judge.
    let mut activity: Option<ProcessActivity> = None;
    let mut observed = Observed::default();
    for scope in input.scopes {
        let dir = Path::new(&scope.path);
        if input
            .home
            .is_some_and(|home| Path::new(home).starts_with(dir))
        {
            continue;
        }
        let Some(root) = fs::symlink_metadata(dir)
            .ok()
            .and_then(|metadata| node(dir, &metadata))
        else {
            continue;
        };
        let recorded = format!("{}:{}", root.device, root.inode);
        if recorded != scope.file_identity || root.state() != NodeState::Same {
            continue;
        }
        let listed = entries(dir);
        let names: Vec<String> = listed.iter().map(|(name, _)| name.clone()).collect();
        let catalogued = listed.iter().any(|(name, metadata)| {
            metadata.file_type().is_dir() && catalogue::classify(name, &names).is_some()
        });
        if !catalogued {
            continue;
        }
        let activity = activity.get_or_insert_with(ProcessActivity::capture);
        let live = activity.cwd_inside(dir);
        for (name, metadata) in &listed {
            if !metadata.file_type().is_dir() {
                continue;
            }
            let Some(class) = catalogue::classify(name, &names) else {
                continue;
            };
            let Some(member) = node(&dir.join(name), metadata) else {
                continue;
            };
            let created_at_ms = metadata.created().ok().and_then(ms).unwrap_or(0);
            let created_by = scope
                .runs
                .iter()
                .find(|(_, run)| run.started_ms <= created_at_ms && created_at_ms <= run.ended_ms)
                .map(|(job, _)| job.clone());
            let use_count = scope
                .runs
                .iter()
                .filter(|(_, run)| run.ended_ms >= created_at_ms)
                .count() as u64;
            let mut seen = Seen {
                path: member.path.clone(),
                name: name.clone(),
                class,
                group: GroupIdentity {
                    version: identity::VERSION,
                    root: root.clone(),
                    repository: scope.path.clone(),
                    members: vec![member],
                },
                created_at_ms,
                created_by,
                use_count,
                newest_ms: None,
                bytes: 0,
                walked_at_ms: None,
                protection: None,
            };
            if seen.created_by.is_none() {
                seen.protection = Some(reasons::PROTECTION_OWNERSHIP_UNVERIFIED);
                observed.cost += 1;
            } else if live {
                seen.protection = Some(reasons::PROTECTION_LIVE_BUILD);
                observed.cost += 1;
            } else {
                judge(input, activity, scope, &mut seen, metadata, &mut observed);
            }
            observed.seen.push(seen);
        }
    }
    observed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_decision_clock_moves_the_class_cutoff_to_the_cache_threshold() {
        let limits = Limits {
            cache_inactivity_ms: 5 * DAY_MS,
            ..Limits::default()
        };
        let now = 1_000 * DAY_MS;
        for class in [Class::BuildOutput, Class::Dependency] {
            let shifted = decision_now(class, &limits, now);
            let cutoff = shifted - class.days() * DAY_MS;
            assert_eq!(cutoff, now - threshold_ms(class, &limits));
        }
        assert_eq!(threshold_ms(Class::BuildOutput, &limits), 5 * DAY_MS);
        assert_eq!(
            threshold_ms(Class::Dependency, &limits),
            DEPENDENCY_DAYS * DAY_MS
        );
        assert_eq!(reason(PROTECTION_PROJECT_DATA), "not rebuildable");
        assert_eq!(reason(PROTECTION_ACTIVE_PROCESS), "live build");
        assert_eq!(reason("open file"), "open file");
    }
}
