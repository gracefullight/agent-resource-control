//! Transition detection of the critical-pressure alert recorder and one
//! write through the production storage path.
use super::*;

#[test]
fn only_a_transition_to_critical_and_its_end_become_writes() {
    let mut recorder = Recorder::new();
    let (normal, warning, critical) = (
        MemoryPressure::Normal,
        MemoryPressure::Warning,
        MemoryPressure::Critical,
    );
    recorder.observe(None, None, 1);
    assert!(recorder.pending().is_empty(), "unknown changes nothing");
    recorder.observe(Some(&normal), None, 2);
    recorder.observe(Some(&warning), None, 3);
    recorder.observe(Some(&critical), None, 4);
    recorder.observe(Some(&critical), None, 5);
    recorder.observe(None, None, 6);
    recorder.observe(Some(&warning), Some(&DiskPressure::Critical), 7);
    recorder.observe(Some(&critical), Some(&DiskPressure::Critical), 8);
    use AlertResource::{Disk, Memory};
    assert_eq!(
        recorder.pending(),
        [
            Change::Cleared(Memory, 2),
            Change::Critical(Memory, 4),
            Change::Cleared(Memory, 7),
            Change::Critical(Disk, 7),
            Change::Critical(Memory, 8),
        ]
    );
    assert!(recorder.next_attempt(Instant::now()).is_some());
}

#[test]
fn apply_records_one_alert_per_transition_and_clears_it() {
    let root = std::env::temp_dir().join(format!(
        "arc-pressure-alert-{}-{}",
        std::process::id(),
        arc_core::process_identity::random_job_id().unwrap()
    ));
    std::fs::create_dir(&root).unwrap();
    let mut connection = arc_storage::open_and_migrate(root.join("arc.sqlite3")).unwrap();
    apply(&mut connection, Change::Critical(AlertResource::Memory, 10)).unwrap();
    // A retried write of the same transition adds nothing.
    apply(&mut connection, Change::Critical(AlertResource::Memory, 10)).unwrap();
    apply(&mut connection, Change::Cleared(AlertResource::Memory, 20)).unwrap();
    let read = arc_storage::pressure_alerts::read(&connection).unwrap();
    assert_eq!(read.alerts.len(), 1);
    assert_eq!(read.alerts[0].cleared_at_ms, Some(20));
    let audits: i64 = connection
        .query_row(
            "SELECT count(*) FROM audit_events WHERE event_type='resource.pressure.alert'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(audits, 1);
    drop(connection);
    std::fs::remove_dir_all(root).unwrap();
}
