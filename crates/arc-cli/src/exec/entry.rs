use std::{ffi::OsString, process::ExitCode, time::Instant};

/// The native fixture supplies synthetic facts while exercising this exact run path.
pub(super) fn run_with_classifier(
    argv: Vec<OsString>,
    preserve_environment: bool,
    now: &dyn Fn() -> Instant,
    delivery_now: &dyn Fn() -> Instant,
    classify: &dyn Fn(&[OsString]) -> arc_detector::Classification,
) -> ExitCode {
    super::run::run_with_classifier_and_preparation_clock(
        argv,
        preserve_environment,
        now,
        delivery_now,
        classify,
        &Instant::now,
    )
}

pub(crate) fn run_with_environment(
    argv: Vec<OsString>,
    preserve_environment: bool,
    now: &dyn Fn() -> Instant,
) -> ExitCode {
    run_with_environment_and_notice(
        argv,
        preserve_environment,
        now,
        super::preparation::write_notice_bounded,
    )
}

pub(crate) fn run_with_environment_and_notice(
    argv: Vec<OsString>,
    preserve_environment: bool,
    now: &dyn Fn() -> Instant,
    writer: fn(&str) -> super::preparation::NoticeWrite,
) -> ExitCode {
    super::preparation::with_notice_writer(writer, || {
        run_with_clocks(argv, preserve_environment, now, &Instant::now)
    })
}

pub(super) fn run_with_clocks(
    argv: Vec<OsString>,
    preserve_environment: bool,
    now: &dyn Fn() -> Instant,
    delivery_now: &dyn Fn() -> Instant,
) -> ExitCode {
    super::run::run_with_classifier(
        argv,
        preserve_environment,
        now,
        delivery_now,
        // The daemon applies `traffic.detect_*` when it registers the job
        // (`exec::detection_gate`), so no extra connection is opened here.
        &super::metadata::classify,
    )
}

pub(crate) fn run(argv: Vec<OsString>) -> ExitCode {
    super::run_with_environment(argv, false, &Instant::now)
}

/// The hook route accepts supported literal argv and its silent gh path probe;
/// execution preserves the caller's environment without a lineage variable.
/// `request` links this stage's job record to its request and `event` names
/// the vendor hook event this run delivers; `record` is the conversation
/// record path the hook observed (`--arc-record`); none reaches a child.
pub(crate) fn run_hook(
    argv: Vec<OsString>,
    request: Option<String>,
    event: Option<String>,
    usage: (Option<String>, Option<String>, Option<String>),
    record: Option<OsString>,
) -> ExitCode {
    let (Ok(request), Ok(event), Ok(usage), Ok(record)) = (
        super::stages::parse_request(request),
        super::event_key::parse(event),
        super::usage_fields::parse(usage.0, usage.1, usage.2),
        super::births::record::parse(record),
    ) else {
        return super::invalid();
    };
    if let [option, selected] = argv.as_slice() {
        if option == "--arc-check-gh-path" {
            return if crate::hooks::matches_gh_shell_path(selected) {
                ExitCode::SUCCESS
            } else {
                ExitCode::FAILURE
            };
        }
    }
    if !crate::hooks::literal_argv(&argv) {
        return super::invalid();
    }
    super::event_key::with_event(event, || {
        super::usage_fields::with_usage(usage, || {
            super::stages::with_request(request, || {
                super::births::record::with_record(record, || {
                    super::run_with_environment(argv, true, &Instant::now)
                })
            })
        })
    })
}
