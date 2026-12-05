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
use crate::sweep::project::catalogue::Class;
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
}

fn pressure_order(a: &Key, b: &Key) -> Ordering {
    (a.rebuild_cost, a.use_count, &a.path).cmp(&(b.rebuild_cost, b.use_count, &b.path))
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

#[cfg(test)]
mod tests {
    use super::*;

    fn key(cost: u64, uses: u64, created: u64, path: &str) -> Key {
        Key {
            rebuild_cost: cost,
            use_count: uses,
            created_at_ms: created,
            path: path.into(),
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
