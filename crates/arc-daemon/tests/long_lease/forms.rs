//! TRF-019 items 1-9 on `arcctl classify` and `arcctl exec`.
use crate::{
    common::{assert_released_once, jobs, record, Env},
    fixture::START_BURST,
    journey::{output_with_input, starts},
};
use std::{fs, path::Path};

/// `closing.md` TRF-019 items 1-8 with their expected class and reason.
const FORMS: &[(&[&str], &str, &str)] = &[
    (&["vite"], "DEV_SERVER", "VITE_DEV"),
    (&["vite", "dev"], "DEV_SERVER", "VITE_DEV"),
    (&["vite", "serve"], "DEV_SERVER", "VITE_DEV"),
    (&["next", "dev"], "DEV_SERVER", "NEXT_DEV"),
    (&["webpack", "serve"], "DEV_SERVER", "WEBPACK_SERVE"),
    (&["webpack", "--watch"], "WATCH", "WEBPACK_WATCH"),
    (&["webpack", "-w"], "WATCH", "WEBPACK_WATCH"),
    (&["tsc", "--watch"], "WATCH", "TSC_WATCH"),
    (&["tsc", "-w"], "WATCH", "TSC_WATCH"),
    (&["cargo", "watch", "-x", "check"], "WATCH", "CARGO_WATCH"),
];

fn classify(env: &Env, cwd: &Path, command: &str, marker: &Path) -> [String; 4] {
    let mut cli = env.s.arcctl(&env.f, cwd);
    cli.args(["classify", "--json", "--", command])
        .env("ARC_FIXTURE_MODE", "echo")
        .env("ARC_FIXTURE_MARKER", marker);
    let output = output_with_input(&mut cli, b"", "arcctl classify");
    assert!(output.status.success(), "{command}: {output:?}");
    assert!(output.stderr.is_empty(), "{command}: {output:?}");
    let value: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    ["classification", "locality", "reason", "uncertainty"].map(|key| {
        value[key]
            .as_str()
            .unwrap_or_else(|| panic!("{value}"))
            .to_owned()
    })
}

/// Run `argv` through `arcctl exec` to its end and return the stored record
/// and queue state of the job it created.
fn exec(env: &Env, cwd: &Path, argv: &[&str], class: &str, marker: &Path) -> ([String; 4], String) {
    let before = jobs(&env.db(), class).len();
    let mut command = env.exec(argv, "success", marker);
    command.current_dir(cwd);
    let output = output_with_input(&mut command, b"", "arcctl exec");
    assert!(output.status.success(), "{argv:?}: {output:?}");
    let stored = jobs(&env.db(), class);
    assert_eq!(stored.len(), before + 1, "{argv:?}: one job: {stored:?}");
    let (_, record, state) = stored.last().unwrap().clone();
    (record, state)
}

pub fn every_listed_form_classifies_and_runs_once() {
    // A burst above the number of WATCH forms: no start waits for a token.
    let env = Env::start(
        &[(START_BURST, "watch=16")],
        &["vite", "next", "webpack", "tsc", "cargo", "bun"],
    );
    let classified = env.marker("classify");
    let ran = env.marker("exec");
    let project = env.project.clone();
    for (argv, class, reason) in FORMS {
        let command = argv.join(" ");
        let expected = record(class, reason);
        assert_eq!(
            classify(&env, &project, &command, &classified),
            expected,
            "{command}"
        );
        let before = starts(&ran);
        let (stored, state) = exec(&env, &project, argv, class, &ran);
        assert_eq!(stored, expected, "{command}: stored record");
        assert_eq!(state, "COMPLETED", "{command}");
        assert_eq!(starts(&ran), before + 1, "{command}: one start");
    }

    // Item 9: `bun run dev` whose package script is `vite` reports the
    // leaf's record (the script resolver), and runs `bun` once.
    let bun = env.s.project("bun-project");
    fs::write(
        bun.join("package.json"),
        r#"{"name":"dev-server","scripts":{"dev":"vite"}}"#,
    )
    .unwrap();
    let expected = record("DEV_SERVER", "VITE_DEV");
    assert_eq!(classify(&env, &bun, "bun run dev", &classified), expected);
    let before = starts(&ran);
    let (stored, state) = exec(&env, &bun, &["bun", "run", "dev"], "DEV_SERVER", &ran);
    assert_eq!((stored, state.as_str()), (expected, "COMPLETED"));
    assert_eq!(starts(&ran), before + 1, "bun ran once");

    // Classification started nothing; each long lease was released once.
    assert_eq!(starts(&classified), 0, "classification started a stub");
    let db = env.db();
    assert_released_once(&db, "DEV_SERVER", 6);
    assert_released_once(&db, "WATCH", 5);
    let short: i64 = db
        .query_row("SELECT count(*) FROM permits p JOIN jobs j ON j.id=p.job_id WHERE j.job_class NOT IN ('DEV_SERVER','WATCH')", [], |r| r.get(0))
        .unwrap();
    assert_eq!(short, 0, "no form took a short-job permit");
    drop(db);
    env.finish();
}
