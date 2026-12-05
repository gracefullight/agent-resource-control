//! `arcctl sweep scan`, `sweep run --scan-only` and `sweep inventory` text
//! rendering (headless lane). Each scope is listed with its state so that no
//! folders, no candidates, skipped, unavailable and never-scanned results
//! read differently; a preview names the inventory and the explicit cleanup
//! command and states that scheduled cleanup follows the switches.
use arc_ipc::sweep::{
    inventory::{
        CandidateOwner, InventoryEntry, InventoryResult, LeaseState, ObservationState, ScanResult,
        ScopeObservation,
    },
    owned, SweepKind,
};

fn state(state: ObservationState) -> &'static str {
    match state {
        ObservationState::Observed => "scanned",
        ObservationState::Empty => "nothing registered",
        ObservationState::Skipped => "skipped",
        ObservationState::Unavailable => "unavailable",
        ObservationState::Unscanned => "not scanned yet",
    }
}

fn scope_line(scope: &ScopeObservation) -> String {
    let mut line = format!(
        "{} {} · {}",
        scope.kind.as_str(),
        scope.scope,
        state(scope.state)
    );
    if let Some(reason) = &scope.reason {
        line.push_str(&format!(" ({reason})"));
    }
    line.push_str(&format!(
        " · {} candidates, {} protected",
        scope.candidates, scope.protected
    ));
    line
}

pub(super) fn print_scan(kind: SweepKind, result: &ScanResult) {
    let mut line = format!(
        "{} scan: {} · {} candidates, {} protected, about {} bytes · nothing deleted",
        kind.as_str(),
        state(result.state),
        result.candidates,
        result.protected,
        result.estimated_bytes
    );
    if let Some(reason) = &result.reason {
        line.push_str(&format!(" ({reason})"));
    }
    println!("{line}");
    for scope in &result.scopes {
        println!("  {}", scope_line(scope));
    }
    print_omitted(result.omitted_scopes.count);
    if !result.entries.is_empty() {
        println!("  Shared by several sessions:");
        for entry in &result.entries {
            println!("    {}", entry_line(entry));
        }
    }
    match result.state {
        // Project keeps its registration hint; each owned kind names where
        // its candidates come from.
        ObservationState::Empty => println!("  {}", owned::empty_text(kind)),
        ObservationState::Observed => println!("  {NEXT_STEPS}"),
        _ => {}
    }
}
/// What a preview means for cleanup.
const NEXT_STEPS: &str = "A scan only records candidates. Scheduled cleanup follows the \
    configured switches; details: arcctl sweep inventory; clean up now: arcctl sweep run --now";

fn print_omitted(count: u64) {
    if count != 0 {
        println!("{count} additional scopes omitted.");
    }
}

fn entry_line(entry: &InventoryEntry) -> String {
    let mut line = format!(
        "{} · {} · {} · {}",
        entry.state.as_str(),
        entry.kind.as_str(),
        entry.catalogue_class,
        entry.masked_path
    );
    if let Some(reason) = &entry.protection_reason {
        line.push_str(&format!(" · protected: {reason}"));
    }
    if let Some(bytes) = entry.estimated_bytes {
        line.push_str(&format!(" · about {bytes} bytes"));
    }
    if entry.estimated {
        line.push_str(" · Estimated");
    }
    if !entry.owners.is_empty() {
        let owners: Vec<String> = entry.owners.iter().map(owner_text).collect();
        line.push_str(&format!(" · owners: {}", owners.join(", ")));
        if let Some(kept) = kept_text(entry) {
            line.push_str(&format!(" · {kept}"));
        }
    }
    line
}

fn vendor_text(owner: &CandidateOwner) -> &'static str {
    owner.vendor.map_or("managed", |vendor| vendor.as_str())
}

/// `codex session 5e55105e (active)`: the vendor, the holder's first eight
/// characters and the lease state.
fn owner_text(owner: &CandidateOwner) -> String {
    let short: String = owner.session_id.chars().take(8).collect();
    let state = match owner.lease_state {
        LeaseState::Active => "active",
        LeaseState::Ended => "ended",
    };
    format!("{} session {short} ({state})", vendor_text(owner))
}

/// The plain-words cause of a protected skip whose owners are still active:
/// `kept because a codex session is still active; nothing was deleted`.
pub(super) fn kept_text(entry: &InventoryEntry) -> Option<String> {
    entry.protection_reason.as_ref()?;
    let mut active: Vec<&str> = Vec::new();
    for owner in entry
        .owners
        .iter()
        .filter(|o| o.lease_state == LeaseState::Active)
    {
        let vendor = vendor_text(owner);
        if !active.contains(&vendor) {
            active.push(vendor);
        }
    }
    let who = match active.as_slice() {
        [] => return None,
        [one] => format!("a {one} session is"),
        [rest @ .., last] => format!("{} and {last} sessions are", rest.join(", ")),
    };
    Some(format!(
        "kept because {who} still active; nothing was deleted"
    ))
}

pub(super) fn print_inventory(result: &InventoryResult) {
    if result.scopes.is_empty() {
        println!("No registered folders or Docker scope to show.");
        return;
    }
    for scope in &result.scopes {
        println!("{}", scope_line(scope));
    }
    print_omitted(result.omitted_scopes.count);
    println!(
        "Showing {} of {} candidates.",
        result.entries.len(),
        result.candidates_count
    );
    for entry in &result.entries {
        println!("  {}", entry_line(entry));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use arc_ipc::{jobs::usage::Vendor, sweep::GcState};

    fn owner(vendor: Option<Vendor>, id: &str, lease_state: LeaseState) -> CandidateOwner {
        CandidateOwner {
            vendor,
            session_id: id.into(),
            lease_state,
        }
    }

    #[test]
    fn a_protected_shared_candidate_names_its_active_owners_in_plain_words() {
        let mut entry = InventoryEntry {
            kind: SweepKind::Browser,
            scope_id: "browser".into(),
            resource_type: "browser_profile".into(),
            catalogue_class: "agent-owned".into(),
            masked_path: "~/agent/p".into(),
            state: GcState::Discovered,
            protection_reason: Some("shared lease".into()),
            last_activity_at_ms: None,
            estimated: true,
            estimated_bytes: Some(1),
            owners: vec![
                owner(Some(Vendor::ClaudeCode), &"a".repeat(64), LeaseState::Ended),
                owner(Some(Vendor::Codex), &"b".repeat(64), LeaseState::Active),
            ],
            origin: None,
            anonymous_volumes: Vec::new(),
        };
        assert_eq!(
            kept_text(&entry).as_deref(),
            Some("kept because a codex session is still active; nothing was deleted")
        );
        let line = entry_line(&entry);
        assert!(
            line.contains(
                "owners: claude-code session aaaaaaaa (ended), codex session bbbbbbbb (active)"
            ),
            "{line}"
        );
        entry.owners.push(owner(None, "job", LeaseState::Active));
        entry
            .owners
            .push(owner(Some(Vendor::Codex), "c", LeaseState::Active));
        assert_eq!(
            kept_text(&entry).as_deref(),
            Some("kept because codex and managed sessions are still active; nothing was deleted")
        );
        entry
            .owners
            .iter_mut()
            .for_each(|o| o.lease_state = LeaseState::Ended);
        assert_eq!(kept_text(&entry), None, "no active owner keeps it");
        entry.protection_reason = None;
        entry.owners[0].lease_state = LeaseState::Active;
        assert_eq!(kept_text(&entry), None, "an eligible entry is not kept");
    }
}
