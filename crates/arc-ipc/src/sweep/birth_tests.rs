use super::*;
use serde_json::json;

fn identity() -> ProcessIdentity {
    ProcessIdentity {
        pid: 42,
        start_token: "1700000000000000".into(),
        boot_id: "00000000-0000-0000-0000-000000000000".into(),
    }
}

fn report() -> BirthReport {
    BirthReport {
        kind: SweepKind::Worktree,
        source: BirthSource::Exec,
        job_id: JobId::try_from("0123456789abcdef0123456789abcdef".to_owned()).unwrap(),
        observer: identity(),
        claim: BirthClaim {
            resource_type: "git_worktree".into(),
            resource_identity: "/tmp/w".into(),
            canonical_path: Some("/tmp/w".into()),
            canonical_file_identity: Some("1:2".into()),
            process: None,
            ownership_level: LEVEL_PROVEN.into(),
            evidence: vec!["managed_exec".into()],
        },
        uid: 501,
        executable: None,
        session_key: None,
        lease_id: None,
        exit_code: Some(0),
        observed_at_ms: 1,
        record_path: None,
        lease_open: None,
    }
}

/// A recognizer that claims one resource for argv starting with its word.
struct Word(SweepKind, &'static str);
impl Recognizer for Word {
    fn kind(&self) -> SweepKind {
        self.0
    }
    fn interested(&self, argv: &[OsString]) -> bool {
        argv.first().is_some_and(|a| a == self.1)
    }
    fn recognize(&self, _event: &BirthEvent<'_>) -> Vec<BirthClaim> {
        vec![report().claim]
    }
}

/// Claims on the running child only; `recognize` claims nothing.
struct Started(SweepKind, &'static str);
impl Recognizer for Started {
    fn kind(&self) -> SweepKind {
        self.0
    }
    fn interested(&self, argv: &[OsString]) -> bool {
        argv.first().is_some_and(|a| a == self.1)
    }
    fn recognize(&self, _event: &BirthEvent<'_>) -> Vec<BirthClaim> {
        Vec::new()
    }
    fn started(&self, _event: &BirthEvent<'_>) -> Vec<BirthClaim> {
        vec![report().claim]
    }
}

#[test]
fn a_birth_report_round_trips_and_only_owned_bounded_proven_claims_decode() {
    let good = report();
    assert_eq!(decode_birth(&json!(good)).unwrap(), good);
    let mut project = report();
    project.kind = SweepKind::Project;
    let mut inferred = report();
    inferred.claim.ownership_level = "INFERRED".into();
    let mut relative = report();
    relative.claim.canonical_path = Some("w".into());
    let mut noisy = report();
    noisy.claim.evidence = vec!["e".into(); MAX_EVIDENCE + 1];
    // The hook-observed record path rides only on a conversation claim.
    let mut stray_record = report();
    stray_record.record_path = Some("/tmp/w/t.jsonl".into());
    let mut conversation = stray_record.clone();
    conversation.kind = SweepKind::Conversation;
    assert_eq!(decode_birth(&json!(conversation)).unwrap(), conversation);
    let mut relative_record = conversation.clone();
    relative_record.record_path = Some("t.jsonl".into());
    for bad in [
        project,
        inferred,
        relative,
        noisy,
        stray_record,
        relative_record,
    ] {
        assert!(decode_birth(&json!(bad)).is_err(), "{bad:?}");
    }
    let mut extra = json!(good);
    extra["guess"] = json!(true);
    assert!(decode_birth(&extra).is_err());
    // An open lease is a claim made by a child that is still running.
    let mut open = report();
    open.exit_code = None;
    open.lease_open = Some(true);
    assert_eq!(decode_birth(&json!(open)).unwrap(), open);
    let mut finished = open.clone();
    finished.exit_code = Some(0);
    assert!(decode_birth(&json!(finished)).is_err());
    let mut closed = report();
    closed.lease_open = Some(false);
    assert_eq!(decode_birth(&json!(closed)).unwrap(), closed);
    assert!(decode_birth_result(&json!({"resource_id": "r"})).is_ok());
    assert!(decode_birth_result(&json!({"resource_id": ""})).is_err());
}

#[test]
fn the_registry_runs_only_interested_owned_recognizers() {
    let worktree = Word(SweepKind::Worktree, "git");
    let project = Word(SweepKind::Project, "git");
    let browser = Word(SweepKind::Browser, "chromium");
    let registry: [&dyn Recognizer; 3] = [&worktree, &project, &browser];
    let argv: Vec<OsString> = vec!["git".into(), "worktree".into()];
    assert!(interested(&argv, &registry));
    assert!(!interested(&["ls".into()], &registry));
    let job = report().job_id;
    let event = BirthEvent {
        source: BirthSource::Launch,
        argv: &argv,
        cwd: None,
        exit_code: Some(0),
        process: None,
        uid: 0,
        executable: None,
        job_id: &job,
        session_key: None,
        lease_id: None,
        record_path: None,
    };
    let found = observe(&event, &registry);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].0, SweepKind::Worktree);
    // A recognizer that claims only the running child is invisible at exit
    // and runs at start; one that claims at exit runs nothing at start.
    let child = Started(SweepKind::Process, "git");
    let mut running = event;
    running.exit_code = None;
    assert!(observe(&running, &[&child]).is_empty());
    assert!(observe_started(&running, &[&worktree]).is_empty());
    assert_eq!(observe_started(&running, &[&child]).len(), 1);
    assert_eq!(BirthSource::HookExec.as_str(), "hook_exec");
}
