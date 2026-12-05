use super::*;
use serde_json::json;

fn scope(id: usize, candidates: u64, protected: u64, bytes: u64) -> ScopeObservation {
    ScopeObservation {
        kind: SweepKind::Project,
        scope_id: format!("{id:032x}"),
        scope: "~/…/shared/path".into(),
        state: ObservationState::Observed,
        reason: None,
        observed_at_ms: Some(1),
        candidates,
        protected,
        estimated_bytes: bytes,
    }
}

fn entry(scope: &ScopeObservation) -> InventoryEntry {
    InventoryEntry {
        kind: scope.kind,
        scope_id: scope.scope_id.clone(),
        resource_type: "project_build".into(),
        catalogue_class: "build_output".into(),
        masked_path: "~/…/shared/target".into(),
        state: GcState::Eligible,
        protection_reason: None,
        last_activity_at_ms: Some(1),
        estimated: true,
        estimated_bytes: Some(2),
        owners: Vec::new(),
        origin: None,
        anonymous_volumes: Vec::new(),
    }
}

fn scan(scopes: Vec<ScopeObservation>) -> ScanResult {
    ScanResult {
        state: ObservationState::Observed,
        reason: None,
        observed_at_ms: Some(1),
        scopes,
        omitted_scopes: OmittedScopes::default(),
        repositories: 1,
        candidates: 1,
        protected: 1,
        estimated_bytes: 2,
        entries: Vec::new(),
    }
}

#[test]
fn scan_decoder_checks_each_observed_total_and_overflows() {
    let request = ScanRequest {
        kind: SweepKind::Project,
    };
    let mut skipped = scope(1, 3, 0, 7);
    skipped.state = ObservationState::Skipped;
    skipped.reason = Some("paused".into());
    let good = scan(vec![scope(0, 1, 1, 2), skipped]);
    assert_eq!(decode_scan_result(&json!(good), &request), Ok(good.clone()));
    for field in ["protected", "estimated_bytes", "candidates"] {
        let mut wrong = json!(good);
        wrong[field] = json!(0);
        assert_eq!(
            decode_scan_result(&wrong, &request),
            Err(ERROR_INVALID_REQUEST),
            "{field}"
        );

        let mut overflow = json!(good);
        overflow["scopes"][1]["state"] = json!("observed");
        overflow["scopes"][1]
            .as_object_mut()
            .unwrap()
            .remove("reason");
        for field in ["candidates", field] {
            overflow["scopes"][1][field] = json!(u64::MAX);
        }
        assert_eq!(
            decode_scan_result(&overflow, &request),
            Err(ERROR_INVALID_REQUEST)
        );
    }

    let overflow = scan(vec![scope(0, 1, 1, 2), scope(1, 1, 0, u64::MAX)]);
    assert_eq!(
        decode_scan_result(&json!(overflow), &request),
        Err(ERROR_INVALID_REQUEST)
    );
}

#[test]
fn inventory_decoder_checks_scope_identity_snapshot_state_and_overflow() {
    let first = scope(0, 1, 0, 2);
    let second = scope(1, 1, 0, 2);
    let good = InventoryResult {
        entries: vec![entry(&first), entry(&second)],
        scopes: vec![first, second],
        candidates_count: 2,
        omitted_scopes: OmittedScopes::default(),
    };
    let request = InventoryRequest::default();
    assert_eq!(
        decode_inventory_result(&json!(good), &request),
        Ok(good.clone())
    );

    let mut bad = good.clone();
    bad.entries[0].scope_id = format!("{:032x}", 2);
    assert_eq!(
        decode_inventory_result(&json!(bad), &request),
        Err(ERROR_INVALID_REQUEST)
    );
    bad.entries[0] = good.entries[0].clone();
    bad.entries[0].state = GcState::Verified;
    assert_eq!(
        decode_inventory_result(&json!(bad), &request),
        Err(ERROR_INVALID_REQUEST)
    );
    bad.entries[0] = good.entries[0].clone();
    bad.scopes[1].scope_id = bad.scopes[0].scope_id.clone();
    assert_eq!(
        decode_inventory_result(&json!(bad), &request),
        Err(ERROR_INVALID_REQUEST)
    );
    bad.scopes[1] = good.scopes[1].clone();
    bad.scopes[1].candidates = u64::MAX;
    assert_eq!(
        decode_inventory_result(&json!(bad), &request),
        Err(ERROR_INVALID_REQUEST)
    );
}

#[test]
fn largest_inventory_and_scan_fit_the_client_payload_budget() {
    // Quotes and backslashes consume two encoded bytes. Check both the
    // wire-length ceiling with full-width integers and valid replies with
    // 200 entries and a count from 850 scopes.
    let mut scopes: Vec<_> = (0..MAX_SCOPES)
        .map(|id| {
            let mut s = scope(id, 200, 200, 400);
            s.scope = "\\".repeat(MAX_DISPLAY_BYTES);
            s.state = ObservationState::Skipped;
            s.reason = Some("\"".repeat(MAX_DETAIL_BYTES));
            s
        })
        .collect();
    let entries: Vec<_> = (0..MAX_INVENTORY_ENTRIES)
        .map(|_| {
            let mut e = entry(&scopes[0]);
            e.state = GcState::Discovered;
            e.masked_path = "\"".repeat(MAX_DISPLAY_BYTES);
            e.resource_type = "\\".repeat(MAX_DETAIL_BYTES);
            e.catalogue_class = "\"".repeat(MAX_DETAIL_BYTES);
            e.protection_reason = Some("\\".repeat(MAX_DETAIL_BYTES));
            e
        })
        .collect();
    let omitted = 850 - MAX_SCOPES as u64;
    let inventory = InventoryResult {
        scopes: scopes.clone(),
        entries,
        omitted_scopes: OmittedScopes {
            count: omitted,
            candidates: omitted * 200,
            protected: omitted * 200,
            estimated_bytes: omitted * 400,
        },
        candidates_count: 850 * 200,
    };
    let request = InventoryRequest {
        kind: None,
        limit: Some(MAX_INVENTORY_ENTRIES),
    };
    let payload = json!(inventory);
    assert!(serde_json::to_vec(&payload).unwrap().len() <= MAX_RESULT_BYTES);
    assert_eq!(
        decode_inventory_result(&payload, &request),
        Ok(inventory.clone())
    );

    let mut maximum = inventory;
    for s in &mut maximum.scopes {
        s.candidates = u64::MAX;
        s.protected = u64::MAX;
        s.estimated_bytes = u64::MAX;
        s.observed_at_ms = Some(u64::MAX);
    }
    for e in &mut maximum.entries {
        e.last_activity_at_ms = Some(u64::MAX);
        e.estimated_bytes = Some(u64::MAX);
    }
    maximum.omitted_scopes = OmittedScopes {
        count: u64::MAX,
        candidates: u64::MAX,
        protected: u64::MAX,
        estimated_bytes: u64::MAX,
    };
    maximum.candidates_count = u64::MAX;
    assert!(serde_json::to_vec(&json!(maximum)).unwrap().len() <= MAX_RESULT_BYTES);

    // Include both retained and newly observed scopes.
    let observed = &mut scopes[0];
    observed.state = ObservationState::Observed;
    observed.reason = None;
    let scan = ScanResult {
        scopes,
        omitted_scopes: OmittedScopes {
            count: omitted,
            ..OmittedScopes::default()
        },
        candidates: 200,
        protected: 200,
        estimated_bytes: 400,
        ..scan(Vec::new())
    };
    let payload = json!(scan);
    assert!(serde_json::to_vec(&payload).unwrap().len() <= MAX_RESULT_BYTES);
    assert_eq!(
        decode_scan_result(
            &payload,
            &ScanRequest {
                kind: SweepKind::Project
            }
        ),
        Ok(scan)
    );
}

#[test]
fn display_text_bounds_multibyte_text_and_removes_controls() {
    assert_eq!(display_text("a\nb\u{7f}c"), "a b c");
    let long = display_text(&"界".repeat(MAX_DISPLAY_BYTES));
    assert!(long.ends_with('…') && long.len() <= MAX_DISPLAY_BYTES);
}

fn docker_scope(state: ObservationState, reason: Option<&str>) -> ScopeObservation {
    ScopeObservation {
        kind: SweepKind::Docker,
        scope_id: DOCKER_SCOPE.into(),
        scope: DOCKER_SCOPE.into(),
        state,
        reason: reason.map(Into::into),
        observed_at_ms: None,
        candidates: 0,
        protected: 0,
        estimated_bytes: 0,
    }
}

fn docker_scan(state: ObservationState, scope: ScopeObservation) -> ScanResult {
    ScanResult {
        state,
        reason: scope.reason.clone(),
        observed_at_ms: None,
        scopes: vec![scope],
        omitted_scopes: OmittedScopes::default(),
        repositories: 0,
        candidates: 0,
        protected: 0,
        estimated_bytes: 0,
        entries: Vec::new(),
    }
}

#[test]
fn docker_scan_state_must_match_its_sole_scope() {
    use ObservationState::{Skipped, Unavailable};
    let request = ScanRequest {
        kind: SweepKind::Docker,
    };
    for (state, reason) in [(Skipped, "paused"), (Unavailable, "docker unavailable")] {
        let good = docker_scan(state, docker_scope(state, Some(reason)));
        assert_eq!(decode_scan_result(&json!(good), &request), Ok(good.clone()));

        let mut other_reason = good.clone();
        other_reason.reason = Some("switch off".into());
        assert_eq!(
            decode_scan_result(&json!(other_reason), &request),
            Err(ERROR_INVALID_REQUEST)
        );
    }
    // A switch pause reported over failed discovery, and the reverse.
    for (result, scope) in [(Skipped, Unavailable), (Unavailable, Skipped)] {
        let mismatch = docker_scan(result, docker_scope(scope, Some("paused")));
        assert_eq!(
            decode_scan_result(&json!(mismatch), &request),
            Err(ERROR_INVALID_REQUEST),
            "{result:?} over {scope:?}"
        );
    }
}

#[test]
fn inventory_entries_fill_the_limit_from_displayed_scopes_only() {
    let one = scope(0, 1, 0, 2);
    let request = InventoryRequest {
        kind: None,
        limit: Some(DEFAULT_INVENTORY_ENTRIES),
    };
    let filled = InventoryResult {
        entries: vec![entry(&one)],
        scopes: vec![one.clone()],
        candidates_count: 1,
        omitted_scopes: OmittedScopes::default(),
    };
    assert_eq!(
        decode_inventory_result(&json!(filled), &request),
        Ok(filled.clone())
    );
    // One eligible candidate fits within 50 entries and must be listed.
    let underfilled = InventoryResult {
        entries: Vec::new(),
        ..filled.clone()
    };
    assert_eq!(
        decode_inventory_result(&json!(underfilled), &request),
        Err(ERROR_INVALID_REQUEST)
    );

    // The limit caps the list; the total stays independent of it.
    let three = scope(1, 3, 0, 6);
    let capped_request = InventoryRequest {
        kind: None,
        limit: Some(2),
    };
    let capped = InventoryResult {
        entries: vec![entry(&three), entry(&three)],
        scopes: vec![three],
        candidates_count: 3,
        omitted_scopes: OmittedScopes::default(),
    };
    assert_eq!(
        decode_inventory_result(&json!(capped), &capped_request),
        Ok(capped.clone())
    );
    let mut short = capped.clone();
    short.entries.pop();
    assert_eq!(
        decode_inventory_result(&json!(short), &capped_request),
        Err(ERROR_INVALID_REQUEST)
    );

    // Omitted scopes add to the count without adding listed entries.
    let scopes: Vec<_> = (0..MAX_SCOPES).map(|id| scope(id, 0, 0, 0)).collect();
    let mut displayed = scopes;
    displayed[0] = scope(0, 1, 0, 2);
    let omitted = InventoryResult {
        entries: vec![entry(&displayed[0])],
        scopes: displayed,
        candidates_count: 1 + 40,
        omitted_scopes: OmittedScopes {
            count: 7,
            candidates: 40,
            protected: 0,
            estimated_bytes: 80,
        },
    };
    assert_eq!(
        decode_inventory_result(&json!(omitted), &request),
        Ok(omitted.clone())
    );
}

/// Phase-3-closeout seam: the owner and container fields default empty, are
/// omitted from the wire when empty, and are accepted only where they
/// belong (owners on an owned kind, container fields on a container).
#[test]
fn closeout_candidate_fields_default_empty_and_belong_to_their_kinds() {
    let scope = scope(1, 1, 0, 2);
    let plain = entry(&scope);
    let wire = json!(plain);
    for field in ["owners", "origin", "anonymous_volumes"] {
        assert!(wire.get(field).is_none(), "{wire}");
    }
    let mut parsed: InventoryEntry = serde_json::from_value(wire).unwrap();
    assert_eq!(parsed, plain);
    assert!(valid_entry(&parsed));
    parsed.owners.push(CandidateOwner {
        vendor: None,
        session_id: "job-1".into(),
        lease_state: LeaseState::Active,
    });
    assert!(!valid_entry(&parsed), "a project member lists no owners");
    parsed.kind = SweepKind::Worktree;
    assert!(valid_entry(&parsed));
    parsed.owners.push(parsed.owners[0].clone());
    assert!(!valid_entry(&parsed), "a holder is listed once");
    let mut container = entry(&scope);
    container.origin = Some(docker::CandidateOrigin::ArcCreated);
    assert!(!valid_entry(&container), "only a container has an origin");
    container.kind = SweepKind::Docker;
    container.resource_type = docker::RESOURCE_CONTAINER.into();
    container.anonymous_volumes = vec!["a".repeat(64)];
    assert!(valid_entry(&container));
    let scan_wire = json!(scan(vec![scope]));
    assert!(scan_wire.get("entries").is_none(), "{scan_wire}");
}

/// SWP-024 bound: the largest inventory the daemon can produce (the worst
/// escaped text of the payload-budget case, every entry an owned member
/// listing more than [`candidate::MAX_LISTED_OWNERS`] owners with the
/// longest vendor name) is cut to fit one result by `fit_owners`, keeping
/// as many owners as fit on every entry; a small one keeps all it lists.
#[test]
fn listed_owners_are_cut_to_fit_one_result_and_kept_when_they_fit() {
    use crate::jobs::usage::Vendor;
    let owner = |o: usize| CandidateOwner {
        vendor: Some(Vendor::DeepseekHarness),
        session_id: format!("{o:064x}"),
        lease_state: LeaseState::Active,
    };
    let id = crate::sweep::owned::scope_id(SweepKind::Worktree).unwrap();
    let mut worktree = scope(
        0,
        u64::from(MAX_INVENTORY_ENTRIES),
        MAX_INVENTORY_ENTRIES.into(),
        0,
    );
    worktree.kind = SweepKind::Worktree;
    (worktree.scope_id, worktree.scope) = (id.into(), id.into());
    let mut scopes: Vec<_> = (0..MAX_SCOPES - 1)
        .map(|n| {
            let mut s = scope(n, 0, 0, 0);
            s.scope = "\\".repeat(MAX_DISPLAY_BYTES);
            s.state = ObservationState::Skipped;
            s.reason = Some("\"".repeat(MAX_DETAIL_BYTES));
            s.observed_at_ms = Some(u64::MAX);
            s
        })
        .collect();
    scopes.push(worktree.clone());
    let entries: Vec<InventoryEntry> = (0..MAX_INVENTORY_ENTRIES)
        .map(|_| {
            let mut e = entry(&worktree);
            e.state = GcState::Discovered;
            e.masked_path = "\"".repeat(MAX_DISPLAY_BYTES);
            e.resource_type = "\\".repeat(MAX_DETAIL_BYTES);
            e.catalogue_class = "\"".repeat(MAX_DETAIL_BYTES);
            e.protection_reason = Some("\\".repeat(MAX_DETAIL_BYTES));
            e.estimated_bytes = Some(0);
            e.last_activity_at_ms = Some(u64::MAX);
            e.owners = (0..candidate::MAX_OWNERS).map(owner).collect();
            e
        })
        .collect();
    let mut result = InventoryResult {
        candidates_count: u64::from(MAX_INVENTORY_ENTRIES),
        scopes,
        omitted_scopes: OmittedScopes::default(),
        entries,
    };
    let request = InventoryRequest {
        kind: None,
        limit: Some(MAX_INVENTORY_ENTRIES),
    };
    assert!(serde_json::to_vec(&result).unwrap().len() > MAX_RESULT_BYTES);
    candidate::fit_owners(&mut result, |r| &mut r.entries);
    let bytes = serde_json::to_vec(&result).unwrap().len();
    assert!(bytes <= MAX_RESULT_BYTES, "{bytes} bytes");
    let listed = result.entries[0].owners.len();
    assert!(
        (1..candidate::MAX_LISTED_OWNERS).contains(&listed),
        "{listed}"
    );
    assert!(result.entries.iter().all(|e| e.owners.len() == listed));
    assert!(valid_inventory_result(&result, &request));

    let mut small = scan(vec![worktree]);
    let mut one = entry(&small.scopes[0]);
    one.owners = (0..candidate::MAX_OWNERS).map(owner).collect();
    small.entries = vec![one];
    candidate::fit_owners(&mut small, |r| &mut r.entries);
    assert_eq!(small.entries[0].owners.len(), candidate::MAX_LISTED_OWNERS);
}
