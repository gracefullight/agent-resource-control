//! SWP-024 items 1 and 2: two vendor sessions (Claude Code and Codex, each
//! through `arcctl launch <vendor>`) name the same browser profile; it is one candidate with both owners, kept while either owner
//! is active and deleted once both ended.
use crate::{
    coordination,
    lab::Lab,
    rig::{Rig, Session},
};
use serde_json::{json, Value};

/// The one inventory or scan entry of `profile`, failing on a duplicate.
fn only(entries: &Value, name: &str) -> Value {
    let found: Vec<&Value> = entries
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["masked_path"].as_str().unwrap().ends_with(name))
        .collect();
    assert_eq!(found.len(), 1, "one candidate for {name}: {entries}");
    found[0].clone()
}

fn owners(entry: &Value) -> Vec<(String, String, String)> {
    entry["owners"]
        .as_array()
        .unwrap_or(&Vec::new())
        .iter()
        .map(|o| {
            (
                o["vendor"].as_str().unwrap_or("none").to_owned(),
                o["session_id"].as_str().unwrap().to_owned(),
                o["lease_state"].as_str().unwrap().to_owned(),
            )
        })
        .collect()
}

fn owner(vendor: &str, session: &Session, state: &str) -> (String, String, String) {
    (vendor.into(), session.digest.clone(), state.into())
}

/// SWP-024 item 1: one resource referenced by two vendor sessions is a
/// single candidate with both owners recorded. Two `arcctl launch` births of
/// one profile (Claude Code creates it, Codex reuses it) are one
/// `resource_objects` row with one ACTIVE lease per session and no
/// duplicate candidate; `sweep scan --json` lists it once among its merged
/// entries and `sweep inventory --json` once, each with both vendors and
/// sessions; `sweep metrics` counts its bytes once.
#[test]
fn swp_024_item_1_two_vendor_sessions_of_one_profile_are_one_candidate_with_both_owners() {
    let _serial = coordination::serial();
    let rig = Rig::new(Lab::start());
    let profile = rig.lab.path("shared-profile");
    let claude = rig.session("claude-code", &profile);
    let codex = rig.session("codex", &profile);
    Rig::intact(&profile);

    let resource = rig.resource(&profile);
    assert_eq!(rig.birth_vendors(&resource), ["claude-code", "codex"]);
    assert_eq!(
        rig.leases(&resource),
        [
            (claude.digest.clone(), "ACTIVE".to_owned()),
            (codex.digest.clone(), "ACTIVE".to_owned())
        ]
    );

    let scan = rig
        .lab
        .ok(&["sweep", "scan", "--kind", "browser", "--json"]);
    let scan: Value = serde_json::from_str(scan.trim()).unwrap();
    assert_eq!(scan["kind"], "browser", "{scan}");
    let merged = only(&scan["result"]["entries"], "shared-profile");
    let both = [
        owner("claude-code", &claude, "ACTIVE"),
        owner("codex", &codex, "ACTIVE"),
    ];
    assert_eq!(owners(&merged), both, "{merged}");
    assert_eq!(scan["result"]["candidates"], 1, "{scan}");

    let entry = only(&rig.lab.inventory()["entries"], "shared-profile");
    assert_eq!(owners(&entry), both, "{entry}");
    assert_eq!(entry["catalogue_class"], "agent-owned", "{entry}");
    assert_eq!(entry["protection_reason"], "shared lease", "{entry}");
    let text = rig.lab.ok(&["sweep", "inventory", "--kind", "browser"]);
    assert!(
        text.contains(
            "kept because claude-code and codex sessions are still active; nothing was deleted"
        ),
        "{text}"
    );

    let bytes = entry["estimated_bytes"].as_u64().unwrap();
    assert!(bytes > 0, "{entry}");
    let metrics = rig.lab.metrics();
    assert_eq!(
        metrics["browser.profile.footprint_bytes"],
        json!(bytes),
        "{metrics}"
    );
    claude.end();
    codex.end();
}

/// SWP-024 item 2: it is deleted only after every merged owner is inactive.
/// With the Claude Code session ended and the Codex session active, a
/// cleanup pass records a protected skip whose plain-words cause names the
/// active Codex owner, releases (and audits) the ended owner's lease and
/// deletes nothing. After the Codex session ends, the next pass deletes the
/// profile through the GC ledger with a measured reclaim and its `gc.*`
/// audit rows.
#[test]
fn swp_024_item_2_a_merged_profile_is_deleted_only_after_every_owner_ended() {
    let _serial = coordination::serial();
    let rig = Rig::new(Lab::start());
    let profile = rig.lab.path("merged-profile");
    let claude = rig.session("claude-code", &profile);
    let codex = rig.session("codex", &profile);
    let resource = rig.resource(&profile);
    let (claude_ended, codex_active) = (
        owner("claude-code", &claude, "ENDED"),
        owner("codex", &codex, "ACTIVE"),
    );
    let identity = Lab::identity(&profile);

    claude.end();
    let protected_before = rig.lab.skipped_protected();
    let result = rig.lab.run();
    assert_eq!(
        (result["deleted"].clone(), result["protected"].clone()),
        (json!(0), json!(1)),
        "{result}"
    );
    Rig::intact(&profile);
    assert_eq!(rig.lab.skipped_protected(), protected_before + 1);
    let entry = only(&rig.lab.inventory()["entries"], "merged-profile");
    assert_eq!(entry["protection_reason"], "shared lease", "{entry}");
    assert_eq!(owners(&entry), [codex_active, claude_ended], "{entry}");
    let text = rig.lab.ok(&["sweep", "inventory", "--kind", "browser"]);
    assert!(
        text.contains("kept because a codex session is still active; nothing was deleted"),
        "{text}"
    );
    let row = rig.lab.ledger(&profile);
    let skips = rig.lab.audit(row["id"].as_str().unwrap());
    assert!(
        skips
            .iter()
            .any(|a| a["event_type"] == "gc.candidate.protected"),
        "{skips:?}"
    );
    assert!(
        skips.iter().all(|a| a["event_type"] != "gc.delete.started"),
        "{skips:?}"
    );
    let released = rig.released(&resource);
    assert_eq!(released.len(), 1, "{released:?}");
    assert_eq!(
        (released[0]["vendor"].clone(), released[0]["reason"].clone()),
        (json!("claude-code"), json!("holder exited"))
    );

    codex.end();
    let result = rig.lab.deletes(1);
    assert!(
        result["reclaimed_bytes"].as_u64().unwrap() >= 16 * 4096,
        "{result}"
    );
    assert!(!profile.exists());
    let row = rig.lab.verified_row(&profile, &identity);
    assert!(row["reclaimed"].as_u64().unwrap() >= 16 * 4096, "{row}");
    let audit: Vec<Value> = rig.lab.audit(row["id"].as_str().unwrap());
    let events: Vec<&str> = audit
        .iter()
        .map(|a| a["event_type"].as_str().unwrap())
        .collect();
    for event in ["gc.delete.started", "gc.delete.completed"] {
        assert!(events.contains(&event), "{events:?}");
    }
    let state = rig.lab.query(&format!(
        "SELECT state FROM gc_operations WHERE id='{}'",
        row["id"].as_str().unwrap()
    ));
    assert_eq!(state[0]["state"], "VERIFIED");
    assert!(
        rig.leases(&resource)
            .iter()
            .all(|(_, state)| state == "ENDED"),
        "{:?}",
        rig.leases(&resource)
    );
    assert_eq!(rig.released(&resource).len(), 2);
    assert_eq!(rig.lab.metrics()["gc.browser.removed"], 1);
}
