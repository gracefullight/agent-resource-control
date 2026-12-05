//! The Lane C cases on the classify and exec routes of one real daemon.
//!
//! Each case is classified through built `arcctl classify --json
//! --diagnostics` with its program an offline recording stub, and the start
//! record must stay empty. The same argv then runs once through built
//! `arcctl exec`: the record the daemon admitted and stored, and built
//! `arcctl job diagnostics --json` for that job (the negotiated diagnostics
//! read), must both carry the case's four labelled fields, and the job's
//! permit is released.
use crate::harness::{fields, Harness};
use crate::journey;
use crate::runtime::child_watchdog::Owned;
use std::{
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
    process::Stdio,
};

/// One Lane C case: the command, the project files it needs and its label.
pub struct Case {
    pub id: &'static str,
    pub command: &'static str,
    pub files: &'static [(&'static str, &'static str)],
    /// `[classification, locality, reason, uncertainty]`.
    pub expected: [&'static str; 4],
}

const PACKAGE: &str = r#"{"name":"lane-c","scripts":{"build":"vite build","test":"vitest run"}}"#;

/// DET-003 items 2-4 and the npm, pnpm and Yarn test shorthands.
pub const SHORTHANDS: &[Case] = &[
    shorthand(
        "npm-run-build",
        "npm run build",
        "BUILD",
        "BUN_SCRIPT_BUILD",
    ),
    shorthand("pnpm-build", "pnpm build", "BUILD", "BUN_SCRIPT_BUILD"),
    shorthand("yarn-build", "yarn build", "BUILD", "BUN_SCRIPT_BUILD"),
    shorthand("npm-test", "npm test", "TEST", "BUN_SCRIPT_TEST"),
    shorthand("pnpm-test", "pnpm test", "TEST", "BUN_SCRIPT_TEST"),
    shorthand("yarn-test", "yarn test", "TEST", "BUN_SCRIPT_TEST"),
];
const fn shorthand(
    id: &'static str,
    command: &'static str,
    class: &'static str,
    reason: &'static str,
) -> Case {
    Case {
        id,
        command,
        files: &[("package.json", PACKAGE)],
        expected: [class, "HOST_LOCAL", reason, "NONE"],
    }
}

/// A package script whose leaves are a local build and a proven remote CI
/// dispatch (SRS L727, §8.5): the finite literal pnpm case under the
/// `build` shorthand, which lane C claims. Both routes
/// classify it MIXED; resolving the script must not turn the exec route's
/// answer into another class or UNKNOWN reason.
pub const REMOTE_LEAF: &[Case] = &[Case {
    id: "pnpm-run-build-remote-ci-leaf",
    command: "pnpm run build",
    files: &[
        (
            "package.json",
            r#"{"name":"lane-c","scripts":{"build":"cargo build && gh workflow run ci.yml"}}"#,
        ),
        (
            ".git/config",
            "[remote \"origin\"]\n url = https://github.com/example/app.git\n",
        ),
    ],
    expected: ["MIXED", "MIXED", "COMPOUND_MIXED", "NONE"],
}];
const fn direct(
    id: &'static str,
    command: &'static str,
    class: &'static str,
    reason: &'static str,
) -> Case {
    Case {
        id,
        command,
        files: &[],
        expected: [class, "HOST_LOCAL", reason, "NONE"],
    }
}

/// DET-003 items 5-8 and 10-17.
pub const JS_TS: &[Case] = &[
    direct("vite-build", "vite build", "BUILD", "VITE_BUILD"),
    direct("webpack", "webpack", "BUILD", "WEBPACK_BUILD"),
    direct(
        "esbuild",
        "esbuild src/index.ts --bundle --outdir=dist",
        "BUILD",
        "ESBUILD_BUILD",
    ),
    direct("tsup", "tsup", "BUILD", "TSUP_BUILD"),
    direct("vitest-run", "vitest run", "TEST", "VITEST_TEST"),
    direct("jest", "jest", "TEST", "JEST_TEST"),
    direct(
        "playwright-test",
        "playwright test",
        "TEST",
        "PLAYWRIGHT_TEST",
    ),
    direct("cypress-run", "cypress run", "TEST", "CYPRESS_TEST"),
    direct("biome-check", "biome check", "LINT", "BIOME_LINT"),
    direct("eslint", "eslint .", "LINT", "ESLINT_LINT"),
    direct("tsc-noemit", "tsc --noEmit", "TYPECHECK", "TSC_NOEMIT"),
    direct("oxlint", "oxlint", "LINT", "OXLINT_LINT"),
];

/// DET-003 items 18-21 and 24-29.
pub const PYTHON: &[Case] = &[
    direct("python-m-build", "python -m build", "BUILD", "PYTHON_BUILD"),
    direct("uv-build", "uv build", "BUILD", "UV_BUILD"),
    direct("poetry-build", "poetry build", "BUILD", "POETRY_BUILD"),
    direct("hatch-build", "hatch build", "BUILD", "HATCH_BUILD"),
    direct("tox", "tox", "TEST", "TOX_TEST"),
    direct("nox", "nox", "TEST", "NOX_TEST"),
    direct("ruff-check", "ruff check .", "LINT", "RUFF_LINT"),
    direct("mypy", "mypy .", "TYPECHECK", "MYPY"),
    direct("pyright", "pyright", "TYPECHECK", "PYRIGHT"),
    direct("pylint", "pylint src", "LINT", "PYLINT_LINT"),
];

fn directory(h: &Harness, case: &Case) -> PathBuf {
    let dir = h.s.project(&format!("lane-c-{}", case.id));
    for (name, contents) in case.files {
        let path = dir.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, contents).unwrap();
    }
    dir
}

/// The exec route: the argv runs once through built `arcctl exec` with the
/// offline stub, unchanged; returns the job id and its stored four fields.
pub fn exec_record(h: &Harness, dir: &Path, command: &str) -> (String, [String; 4]) {
    let marker = h.s.home.join("exec-starts");
    let before = journey::starts(&marker);
    let mut exec = h.s.arcctl(&h.f, dir);
    exec.arg("exec")
        .arg("--")
        .args(command.split(' '))
        .env("ARC_FIXTURE_MODE", "echo")
        .env("ARC_FIXTURE_MARKER", &marker)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = Owned::spawn(&mut exec).unwrap();
    let observer = child.child.id();
    child
        .child
        .stdin
        .take()
        .unwrap()
        .write_all(b"in\n")
        .unwrap();
    let status = child.wait("arcctl exec").unwrap();
    let mut stdout = Vec::new();
    child
        .child
        .stdout
        .take()
        .unwrap()
        .read_to_end(&mut stdout)
        .unwrap();
    let mut stderr = Vec::new();
    child
        .child
        .stderr
        .take()
        .unwrap()
        .read_to_end(&mut stderr)
        .unwrap();
    let detail = format!(
        "{command}: {status:?} {} {}",
        String::from_utf8_lossy(&stdout),
        String::from_utf8_lossy(&stderr)
    );
    assert_eq!(status.code(), Some(17), "{detail}");
    assert!(stdout.starts_with(b"in\n"), "{detail}");
    let child: serde_json::Value = serde_json::from_slice(&stdout[3..]).unwrap();
    let args: Vec<Vec<u8>> = command
        .split(' ')
        .skip(1)
        .map(|w| w.as_bytes().to_vec())
        .collect();
    assert_eq!(child["args"], serde_json::json!(args), "{detail}");
    assert_eq!(journey::starts(&marker), before + 1, "{detail}");
    journey::database(&h.f)
        .query_row(
            "SELECT j.id,j.job_class,j.locality,l.classification_reason,\
             l.classification_uncertainty FROM jobs j \
             JOIN job_lifecycle l ON l.job_id=j.id WHERE l.observer_pid=?1",
            [observer],
            |row| {
                Ok((
                    row.get(0)?,
                    [row.get(1)?, row.get(2)?, row.get(3)?, row.get(4)?],
                ))
            },
        )
        .unwrap_or_else(|error| panic!("{detail}: {error}"))
}

/// `arcctl job diagnostics <id> --json`: the negotiated stored record.
fn diagnostics(h: &Harness, dir: &Path, job: &str) -> [String; 4] {
    let mut cli = h.s.arcctl(&h.f, dir);
    cli.args(["job", "diagnostics", job, "--json"]);
    let output = journey::output_with_input(&mut cli, b"", "arcctl job diagnostics");
    assert!(output.status.success(), "{job}: {output:?}");
    let value: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    fields(&value["classification"])
}

fn active_permits(h: &Harness) -> i64 {
    journey::database(&h.f)
        .query_row(
            "SELECT count(*) FROM permits WHERE state='ACTIVE'",
            [],
            |row| row.get(0),
        )
        .unwrap()
}

/// Every case on all routes against the harness daemon: classify, the exec
/// record and the job diagnostics carry the same four fields. Classification
/// starts no stub; each exec starts its stub exactly once.
pub fn check(h: &Harness, cases: &[Case]) {
    for case in cases {
        h.stub(case.command.split(' ').next().unwrap());
    }
    for case in cases {
        let dir = directory(h, case);
        let expected = case.expected.map(str::to_owned);
        let shown = h.classify(&dir, case.command);
        assert_eq!(fields(&shown), expected, "{}: {shown}", case.command);
        assert_eq!(h.starts(), 0, "classification started a stub");
        let (job, stored) = exec_record(h, &dir, case.command);
        assert_eq!(stored, expected, "exec route: {}", case.command);
        assert_eq!(
            diagnostics(h, &dir, &job),
            expected,
            "job diagnostics: {}",
            case.command
        );
        assert_eq!(active_permits(h), 0, "{}: permit released", case.command);
    }
    assert_eq!(h.starts(), 0, "classification started a stub");
}
