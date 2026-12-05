//! The order in which eligible caches are removed (SRS 12.10 L1556,
//! SWP-016, SWP-023).
//!
//! Under Disk Pressure the cheapest-to-rebuild, least-used cache goes
//! first: light test caches, then build outputs, then heavy compiled
//! outputs, then shared dependency caches (the L1556 sequence within this
//! kind), and within one rebuild cost the lower use frequency (tracked runs
//! that used the cache) first. Otherwise the order is the creation order.
//! Both orders end on the canonical path, so equal inputs always give the
//! same order. Ranking only orders the eligible list it is given; it never
//! adds a candidate to it.
//!
//! POL-009 (Lane B): while `learning.enabled` is ON, [`learned`] folds the
//! measured cost of each candidate's producing job into its learned rebuild
//! cost (`arc_storage::learning::rebuild_cost`) and, under Disk Pressure,
//! orders by it: a candidate's cost is its learned rebuild CPU (else wall
//! time) once confident,
//! else the nominal wall time of its static tier (monotone, so with nothing
//! learned the order is the static one). A higher learned cost is removed
//! later. With learning OFF nothing is learned and the static order holds.
use crate::sweep::project::catalogue::Class;
use arc_policy::learning::{rebuild_cost as rule, LearningReason};
use arc_storage::learning::rebuild_cost as store;
use std::cmp::Ordering;

/// Light test and tool caches, rebuilt in seconds.
const LIGHT: [&str; 7] = [
    ".pytest_cache",
    "__pycache__",
    ".mypy_cache",
    "coverage",
    ".parcel-cache",
    ".cache",
    ".turbo",
];
/// Heavy compiled outputs, rebuilt in minutes.
const HEAVY: [&str; 3] = ["target", "DerivedData", ".gradle"];

/// The rebuild cost of one catalogue directory: 1 light test cache, 2 build
/// output, 3 heavy compiled output, 4 shared dependency cache.
pub(super) fn rebuild_cost(class: Class, name: &str) -> u64 {
    match class {
        Class::Dependency => 4,
        Class::BuildOutput if LIGHT.contains(&name) => 1,
        Class::BuildOutput if HEAVY.contains(&name) => 3,
        Class::BuildOutput => 2,
    }
}

/// The ranking inputs of one eligible cache.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Key {
    pub(super) rebuild_cost: u64,
    pub(super) use_count: u64,
    pub(super) created_at_ms: u64,
    pub(super) path: String,
    /// POL-009: the candidate key, the catalogue `class:name`, the producing
    /// job, and the learned wall time applied under pressure.
    pub(super) candidate: Option<String>,
    pub(super) kind: String,
    pub(super) producer: Option<String>,
    pub(super) learned_cost_ms: Option<u64>,
}

fn pressure_order(a: &Key, b: &Key) -> Ordering {
    let cost = |k: &Key| rule::cost(k.rebuild_cost, k.learned_cost_ms);
    (cost(a), a.use_count, &a.path).cmp(&(cost(b), b.use_count, &b.path))
}

fn creation_order(a: &Key, b: &Key) -> Ordering {
    (a.created_at_ms, &a.path).cmp(&(b.created_at_ms, &b.path))
}

/// Sort `items` by their keys: the SWP-023 order under pressure, else the
/// creation order.
pub(super) fn order<T>(items: &mut [T], pressure: bool, key: impl Fn(&T) -> &Key) {
    if pressure {
        items.sort_by(|a, b| pressure_order(key(a), key(b)));
    } else {
        items.sort_by(|a, b| creation_order(key(a), key(b)));
    }
}

/// POL-009 (Lane B): learn each eligible cache's rebuild cost and, under
/// Disk Pressure, apply it to its [`Key`], inside the recording transaction,
/// before [`order`]. When the learned order differs from the static one,
/// each candidate whose rank moved gets one `policy.changed` row with reason
/// `rebuild_cost_ordered`. It only reorders; it never adds or removes a
/// candidate, and with `learning.enabled` OFF it changes nothing.
pub(super) fn learned<T>(
    connection: &rusqlite::Connection,
    items: &mut [T],
    pressure: bool,
    mut key: impl FnMut(&mut T) -> &mut Key,
) -> arc_storage::jobs::JobResult<()> {
    if !arc_storage::learning::gate(connection)?.learning_active() {
        return Ok(());
    }
    let tuning = arc_storage::learning::tuning();
    let now = super::pass::now();
    let mut keys = Vec::with_capacity(items.len());
    for item in items.iter_mut() {
        let key = key(item);
        let Some(candidate) = key.candidate.clone() else {
            keys.push(key.clone());
            continue;
        };
        if let Some(job) = &key.producer {
            store::learn(connection, &candidate, &key.kind, job, &tuning, now)?;
        }
        let learned = store::estimate(connection, &candidate)?.map(|cost| rule::Learned {
            sample_count: cost.sample_count,
            wall_ms: cost.wall_ms,
            cpu_millis: cost.cpu_millis,
        });
        key.learned_cost_ms = pressure
            .then(|| learned.and_then(|l| rule::applied(&l, &tuning)))
            .flatten();
        keys.push(key.clone());
    }
    if !pressure || keys.iter().all(|k| k.learned_cost_ms.is_none()) {
        return Ok(());
    }
    let mut learned_order: Vec<&Key> = keys.iter().collect();
    learned_order.sort_by(|a, b| pressure_order(a, b));
    let statics: Vec<Key> = keys
        .iter()
        .map(|k| Key {
            learned_cost_ms: None,
            ..k.clone()
        })
        .collect();
    let mut static_order: Vec<&Key> = statics.iter().collect();
    static_order.sort_by(|a, b| pressure_order(a, b));
    for (rank, moved) in learned_order.iter().enumerate() {
        if static_order[rank].path == moved.path {
            continue;
        }
        let Some(candidate) = &moved.candidate else {
            continue;
        };
        let Some(cost) = store::estimate(connection, candidate)? else {
            continue;
        };
        let learned = rule::Learned {
            sample_count: cost.sample_count,
            wall_ms: moved.learned_cost_ms.and(cost.wall_ms),
            cpu_millis: moved.learned_cost_ms.and(cost.cpu_millis),
        };
        let mut evidence = store::evidence(candidate, &learned, cost.confidence_permille);
        evidence.host_profile = arc_storage::learning::host_profile();
        arc_storage::learning::audit(
            connection,
            LearningReason::RebuildCostOrdered,
            &evidence,
            now,
        )?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(cost: u64, uses: u64, created: u64, path: &str) -> Key {
        Key {
            rebuild_cost: cost,
            use_count: uses,
            created_at_ms: created,
            path: path.into(),
            candidate: None,
            kind: "build_output".into(),
            producer: None,
            learned_cost_ms: None,
        }
    }

    fn paths(keys: &[Key]) -> Vec<&str> {
        keys.iter().map(|k| k.path.as_str()).collect()
    }

    #[test]
    fn pressure_orders_by_rebuild_cost_then_use_and_otherwise_by_creation() {
        let input = vec![
            key(3, 1, 10, "/a/target"),
            key(1, 3, 20, "/b/.pytest_cache"),
            key(4, 1, 30, "/c/node_modules"),
            key(1, 1, 40, "/d/.pytest_cache"),
        ];
        let mut ranked = input.clone();
        order(&mut ranked, true, |k| k);
        assert_eq!(
            paths(&ranked),
            [
                "/d/.pytest_cache",
                "/b/.pytest_cache",
                "/a/target",
                "/c/node_modules"
            ]
        );
        let mut normal = input.clone();
        order(&mut normal, false, |k| k);
        assert_eq!(paths(&normal), paths(&input));
        // Deterministic: any input permutation gives the same order.
        let mut reversed: Vec<Key> = input.iter().rev().cloned().collect();
        order(&mut reversed, true, |k| k);
        assert_eq!(reversed, ranked);
        // Ties end on the path.
        let mut tied = vec![key(2, 1, 5, "/z/dist"), key(2, 1, 5, "/y/dist")];
        order(&mut tied, true, |k| k);
        assert_eq!(paths(&tied), ["/y/dist", "/z/dist"]);
    }

    #[test]
    fn rebuild_cost_follows_the_l1556_sequence() {
        assert_eq!(rebuild_cost(Class::BuildOutput, ".pytest_cache"), 1);
        assert_eq!(rebuild_cost(Class::BuildOutput, "dist"), 2);
        assert_eq!(rebuild_cost(Class::BuildOutput, "target"), 3);
        assert_eq!(rebuild_cost(Class::Dependency, "node_modules"), 4);
    }
}
