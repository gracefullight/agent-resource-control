//! Evidence for a managed Go child whose records differ from direct execution.
//! The direct records are kept as `direct.jsonl` beside the managed report in
//! the fixture a failing test preserves, and the single-line message names
//! each differing entry first, so a truncated runner summary still shows it.
//! Only variable names are printed; values stay in the local fixture files.
use serde_json::Value;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::Path,
};

pub(super) fn assert_same(project: &Path, direct: &[Value], managed: &[Value]) {
    if managed == direct {
        return;
    }
    let kept: String = direct.iter().map(|record| format!("{record}\n")).collect();
    fs::write(project.join("direct.jsonl"), kept).unwrap();
    panic!(
        "assertion failed: {}; the complete child environment and cwd must match direct Go execution",
        difference(direct, managed)
    );
}

fn variables(record: Option<&Value>) -> BTreeMap<String, String> {
    record
        .and_then(|record| record["environment"].as_array())
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(|entry| match entry.split_once('=') {
            Some((key, value)) => (key.to_owned(), value.to_owned()),
            None => (entry.to_owned(), String::new()),
        })
        .collect()
}

fn names<'a>(keys: impl Iterator<Item = &'a String>) -> String {
    keys.cloned().collect::<Vec<_>>().join(",")
}

pub(super) fn difference(direct: &[Value], managed: &[Value]) -> String {
    let mut parts = Vec::new();
    if direct.len() != managed.len() {
        parts.push(format!(
            "records direct={} managed={}",
            direct.len(),
            managed.len()
        ));
    }
    let (left, right) = (variables(direct.first()), variables(managed.first()));
    let (left_keys, right_keys): (BTreeSet<_>, BTreeSet<_>) =
        (left.keys().collect(), right.keys().collect());
    let only_managed = names(right_keys.difference(&left_keys).copied());
    let only_direct = names(left_keys.difference(&right_keys).copied());
    let changed = names(
        left.keys()
            .filter(|key| right.get(*key).is_some_and(|value| value != &left[*key])),
    );
    for (label, keys) in [
        ("only managed", only_managed),
        ("only direct", only_direct),
        ("changed", changed),
    ] {
        if !keys.is_empty() {
            parts.push(format!("{label}: {keys}"));
        }
    }
    if let (Some(left), Some(right)) = (direct.first(), managed.first()) {
        for field in ["label", "present", "value", "cwd"] {
            if left[field] != right[field] {
                parts.push(format!("{field} differs"));
            }
        }
    }
    if parts.is_empty() {
        parts.push("later records differ".to_owned());
    }
    parts.join("; ")
}

#[test]
fn environment_difference_names_each_differing_variable_without_values() {
    let record = |environment: &[&str], cwd: &str| serde_json::json!({"label":"probe","present":false,"value":"","environment":environment,"cwd":cwd});
    let direct = [record(&["A=1", "B=secret-direct", "C=same"], "/a")];
    let managed = [record(&["A=2", "C=same", "D=secret-managed"], "/b")];
    let text = difference(&direct, &managed);
    assert_eq!(
        text,
        "only managed: D; only direct: B; changed: A; cwd differs"
    );
    assert!(!text.contains("secret"));
    assert_eq!(
        difference(&direct, &[direct[0].clone(), direct[0].clone()]),
        "records direct=1 managed=2"
    );
    let reordered = [direct[0].clone(), managed[0].clone()];
    assert_eq!(
        difference(&reordered, &[direct[0].clone(), direct[0].clone()]),
        "later records differ"
    );
}

#[test]
fn differing_records_fail_and_keep_the_direct_records() {
    let root = std::env::temp_dir().join(format!(
        "arc-env-diff-{}",
        arc_core::process_identity::random_job_id().unwrap()
    ));
    fs::create_dir_all(&root).unwrap();
    let direct = [serde_json::json!({"label":"probe","environment":["A=1"],"cwd":"/a"})];
    let managed = [serde_json::json!({"label":"probe","environment":["A=1","B=2"],"cwd":"/a"})];
    assert_same(&root, &direct, &direct);
    assert!(!root.join("direct.jsonl").exists());
    let failure = std::panic::catch_unwind(|| assert_same(&root, &direct, &managed)).unwrap_err();
    let message = failure.downcast_ref::<String>().unwrap();
    assert!(
        message.starts_with("assertion failed: only managed: B;"),
        "{message}"
    );
    assert_eq!(
        fs::read_to_string(root.join("direct.jsonl")).unwrap(),
        format!("{}\n", direct[0])
    );
    fs::remove_dir_all(root).unwrap();
}
