//! `arcctl sweep history` and `sweep run --now` rendering (contract). Each
//! Activity line shows the masked path, the catalogue class, the last-activity
//! evidence, the protection reason, the measured reclaimed bytes (or the
//! estimated size of a candidate) and the Estimated label (SRS 12.14).
//!
//! Lane C (SWP-020): a real delete's `reclaimed N bytes` is the measured
//! amount and carries no label unless its evidence is an estimate (a Docker
//! image or volume: `Estimated`); every candidate that has only an expected
//! size (scan-only, switch OFF, protected, not yet deleted) is labelled
//! `Estimated`.
use arc_ipc::sweep::{owned, ActivityEntry, HistoryResult, RunResult, SweepKind};

pub(super) fn print(result: &HistoryResult) {
    if result.entries.is_empty() {
        println!("No sweep activity recorded.");
        return;
    }
    for entry in &result.entries {
        println!("{}", line(entry));
    }
}

fn line(entry: &ActivityEntry) -> String {
    let mut line = format!(
        "{} · {} · {} · {}",
        entry.state.as_str(),
        entry.kind.as_str(),
        entry.catalogue_class,
        entry.masked_path
    );
    if !entry.last_activity_evidence.is_empty() {
        line.push_str(&format!(
            " · last activity: {}",
            entry.last_activity_evidence
        ));
    }
    if let Some(reason) = &entry.protection_reason {
        line.push_str(&format!(" · protected: {reason}"));
    }
    let expected_only = match (entry.reclaimed_bytes, entry.estimated_bytes) {
        (Some(bytes), _) => {
            line.push_str(&format!(" · reclaimed {bytes} bytes · Permanent removal"));
            false
        }
        (None, Some(bytes)) => {
            line.push_str(&format!(" · about {bytes} bytes"));
            true
        }
        (None, None) => false,
    };
    if entry.estimated || expected_only {
        line.push_str(" · Estimated");
    }
    line
}

pub(super) fn print_run(kind: SweepKind, result: &RunResult) {
    let mode = if result.scan_only {
        " (Scan only: no deletion)"
    } else {
        ""
    };
    let gate = result
        .gate
        .as_deref()
        .map(|gate| format!(" Stopped: {gate}."))
        .unwrap_or_default();
    println!("{}", run_line(kind, result, mode, &gate));
}

/// Project and Docker keep their summary; an owned kind has no repositories
/// and names what `deleted` counts (`removed`, `terminated`).
fn run_line(kind: SweepKind, result: &RunResult, mode: &str, gate: &str) -> String {
    let repositories = if kind.is_owned() {
        String::new()
    } else {
        format!("{} repositories, ", result.repositories)
    };
    format!(
        "{} sweep{mode}: {repositories}{} candidates, {} protected, {} {}, {} failed, {} bytes reclaimed.{gate}",
        kind.as_str(),
        result.candidates,
        result.protected,
        result.deleted,
        owned::run_verb(kind),
        result.failed,
        result.reclaimed_bytes
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use arc_ipc::sweep::GcState;

    fn entry() -> ActivityEntry {
        ActivityEntry {
            kind: SweepKind::Project,
            resource_type: "project_build_output".into(),
            catalogue_class: "build_output".into(),
            masked_path: "~/work/app/target".into(),
            state: GcState::Verified,
            protection_reason: None,
            error_code: None,
            last_activity_at_ms: Some(1),
            last_activity_evidence: "tree mtime 31 days ago; Git HEAD reflog 31 days ago (v1)"
                .into(),
            estimated: false,
            estimated_bytes: Some(4096),
            reclaimed_bytes: Some(8192),
            attempt_count: 0,
            updated_at_ms: 2,
        }
    }

    #[test]
    fn an_activity_line_shows_path_class_evidence_and_the_reclaimed_bytes() {
        assert_eq!(
            line(&entry()),
            "VERIFIED · project · build_output · ~/work/app/target · last activity: \
             tree mtime 31 days ago; Git HEAD reflog 31 days ago (v1) · \
             reclaimed 8192 bytes · Permanent removal"
        );
    }

    #[test]
    fn each_kind_names_what_its_pass_did() {
        let result = RunResult {
            candidates: 3,
            protected: 1,
            deleted: 2,
            ..RunResult::default()
        };
        assert_eq!(
            run_line(SweepKind::Project, &result, "", ""),
            "project sweep: 0 repositories, 3 candidates, 1 protected, 2 deleted, 0 failed, 0 bytes reclaimed."
        );
        assert_eq!(
            run_line(SweepKind::Process, &result, "", ""),
            "process sweep: 3 candidates, 1 protected, 2 terminated, 0 failed, 0 bytes reclaimed."
        );
        assert!(run_line(SweepKind::Worktree, &result, "", "").contains(" 2 removed,"));
    }

    #[test]
    fn an_estimated_candidate_is_labelled_and_a_protected_one_names_its_reason() {
        let mut candidate = entry();
        candidate.state = GcState::Discovered;
        candidate.reclaimed_bytes = None;
        candidate.estimated = true;
        candidate.protection_reason = Some("open file".into());
        let text = line(&candidate);
        assert!(
            text.contains(" · protected: open file · about 4096 bytes · Estimated"),
            "{text}"
        );
    }

    #[test]
    fn swp_020_measured_delete_is_unlabelled_expected_size_and_docker_are_estimated() {
        let measured = line(&entry());
        assert!(!measured.to_lowercase().contains("estimate"), "{measured}");
        let mut candidate = entry();
        candidate.state = GcState::Eligible;
        candidate.reclaimed_bytes = None;
        let expected = line(&candidate);
        assert!(
            expected.ends_with(" · about 4096 bytes · Estimated"),
            "{expected}"
        );
        let mut docker = entry();
        docker.kind = SweepKind::Docker;
        docker.estimated = true;
        let image = line(&docker);
        assert!(image.to_lowercase().contains("estimate"), "{image}");
        assert_eq!(image.matches("Estimated").count(), 1, "{image}");
    }
}
