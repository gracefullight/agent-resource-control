//! `traffic.detect_build`, `traffic.detect_test`, `traffic.detect_lint`
//! (SRS 15.5 L2129-L2131): closing items 1-4 of each list. A case of
//! `switch_catalogue::lane_a_switches_on_the_user_job_path`.
use super::rig::{Rig, CLASSES};
use std::fs;

/// The SRS 15.5 key whose OFF state stops detection of `class`.
fn key_of(class: &str) -> &'static str {
    match class {
        "BUILD" => "traffic.detect_build",
        "TEST" => "traffic.detect_test",
        _ => "traffic.detect_lint",
    }
}

/// For each key in turn, committed OFF (one `policy.changed` row) while
/// the holder is RUNNING on its permit:
///
/// - `arcctl classify` reports that class's command, and a project
///   `bun run <script>` refined client-side to it (`TYPECHECK` for Lint &
///   Typecheck), as UNKNOWN with reason `DETECTION_DISABLED_BY_SWITCH`; the
///   other two classes keep theirs;
/// - its command through `arcctl exec`, `arcctl hook-exec` and the
///   installed Claude Code hook completes although the holder holds the
///   whole budget: it is recorded UNKNOWN/OBSERVE with that reason, has no
///   queue entry and no permit, and its stub start equals running the
///   command with ARC absent;
/// - the other two classes still queue behind the holder and are admitted
///   with a permit once it exits with its own status;
///
/// and committed ON again the class is detected, refined and admitted again.
pub fn each_detect_switch_records_only_its_class_unknown_observe_on_every_route(rig: &Rig) {
    // Client-side refinement: these scripts are only classified from the
    // project's package.json (`classify::workspace::refine`).
    fs::write(
        rig.project.join("package.json"),
        r#"{"name":"lane-a","scripts":{"build":"vite build","test":"vitest run","typecheck":"tsc --noEmit"}}"#,
    )
    .unwrap();
    // Typecheck is governed by `traffic.detect_lint` (Lint & Typecheck).
    let refined = [
        ("BUILD", "bun run build"),
        ("TEST", "bun run test"),
        ("TYPECHECK", "bun run typecheck"),
    ];

    for (index, (off_class, off_command)) in CLASSES.into_iter().enumerate() {
        let key = key_of(off_class);
        let (holder, holder_id) = rig.hold();
        // A committed change from the SRS 15.5 default ON at revision 0.
        assert_eq!(rig.switch(key, false), 1);
        assert_eq!(rig.changes(key), 1);

        // `arcctl classify` names the switch, after refinement too.
        for (position, (class, command)) in CLASSES.into_iter().enumerate() {
            let (got, reason) = rig.classify(command);
            if position == index {
                assert_eq!(
                    (got.as_str(), reason.as_str()),
                    ("UNKNOWN", "DETECTION_DISABLED_BY_SWITCH"),
                    "{key} OFF: {command}"
                );
            } else {
                assert_eq!(got, class, "{key} OFF: {command}");
            }
        }
        let (_, script) = refined[index];
        assert_eq!(
            rig.classify(script),
            (
                "UNKNOWN".to_owned(),
                "DETECTION_DISABLED_BY_SWITCH".to_owned()
            ),
            "{key} OFF: {script}"
        );

        // Every route records it UNKNOWN/OBSERVE and never queues it.
        let baseline = rig.run(off_command);
        let sources = [
            rig.exec_source(off_command),
            rig.hook_exec_source(off_command),
            rig.rewrite("claude", off_command, &format!("off-{index}")),
        ];
        for source in sources {
            let (ran, job) = rig.run_recorded(&source);
            assert_eq!(ran, baseline, "{key} OFF: {source}");
            assert_eq!(
                (
                    job.class.as_str(),
                    job.reason.as_str(),
                    job.uncertainty.as_str(),
                    job.outcome.as_str()
                ),
                (
                    "UNKNOWN",
                    "DETECTION_DISABLED_BY_SWITCH",
                    "OBSERVE",
                    "EXITED"
                ),
                "{key} OFF: {source}"
            );
            assert_eq!(
                (job.queue_entries, job.permits, job.governor_mode.as_str()),
                (0, 0, "-"),
                "{key} OFF: {source}: {job:?}"
            );
        }

        // The other classes still queue behind the holder.
        let mut queued = Vec::new();
        for (class, command) in CLASSES.into_iter().filter(|(c, _)| *c != off_class) {
            let job = rig.background(command, &format!("queued-{index}-{class}"));
            let id = rig.queued(&job);
            queued.push((class, job, id));
        }
        assert_eq!(rig.permit(&holder_id), "ACTIVE");
        rig.release(holder, &holder_id);
        for (class, job, id) in queued {
            assert_eq!(rig.finish(job), Some(7), "{key} OFF: {class}");
            let job = rig.job(&id);
            assert_eq!((job.class.as_str(), job.permits), (class, 1), "{job:?}");
        }

        // ON detects and admits the class again.
        assert_eq!(rig.switch(key, true), 2);
        assert_eq!(rig.changes(key), 2);
        assert_eq!(rig.classify(script).0, refined[index].0);
        let (ran, job) = rig.run_recorded(&rig.exec_source(off_command));
        assert_eq!(ran.status, Some(7));
        assert_eq!(
            (job.class.as_str(), job.permits, job.governor_mode.as_str()),
            (off_class, 1, "SCHEDULED"),
            "{key} ON: {job:?}"
        );
    }
}
