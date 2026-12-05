//! The DET-015 corpus harness, shared by the detector catalogue targets.
//!
//! One real daemon serves every case of a test. Each case is classified
//! through built `arcctl classify --json --diagnostics` with a cleared
//! environment, a temporary HOME and explicit configuration paths
//! (`journey::Sandbox`), in its own project directory holding only the
//! project files the case names. Every program a case names is an offline
//! stub that records any start; classification must leave that record empty.
#![allow(dead_code)] // Each target uses the subset it needs.
use crate::journey::{self, output_with_input, Sandbox};
use crate::runtime::{Fixture, OwnedChild};
use serde::Deserialize;
use std::{
    cell::RefCell,
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
};

/// One labelled case. Data files hold a JSON array of these.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Case {
    /// Unique across all data files; also the case's directory name.
    pub id: String,
    /// The exact command string, as `arcctl classify` receives it.
    pub command: String,
    /// Project files written into the case directory before classifying.
    #[serde(default)]
    pub files: BTreeMap<String, String>,
    /// `[classification, locality, reason, uncertainty]`.
    pub expected: [String; 4],
    /// A remote CI or remote execution command (§8.5): never local compute.
    #[serde(default)]
    pub remote: bool,
    /// The SRS line or closing-list item the label comes from.
    pub source: String,
}

pub fn load(text: &str) -> Vec<Case> {
    serde_json::from_str(text).expect("corpus data file is a JSON array of cases")
}

/// The misclassification counts of one run.
#[derive(Debug, Default)]
pub struct Tally {
    pub denominator: usize,
    pub mismatches: Vec<String>,
    pub remote_as_local: Vec<String>,
}

pub struct Harness {
    pub f: Fixture,
    pub s: Sandbox,
    daemon: Option<OwnedChild>,
    stubs: RefCell<BTreeSet<String>>,
}

impl Harness {
    /// One isolated daemon for every case of this test.
    pub fn start() -> Self {
        let f = Fixture::new();
        let s = Sandbox::new(&f);
        let daemon = f.spawn_isolated("");
        Self {
            f,
            s,
            daemon: Some(daemon),
            stubs: RefCell::new(BTreeSet::new()),
        }
    }
    /// Make `program` a recording offline stub on the sandbox PATH.
    pub fn stub(&self, program: &str) {
        let name = program.rsplit('/').next().unwrap_or(program).to_owned();
        if !name.is_empty() && self.stubs.borrow_mut().insert(name.clone()) {
            self.s.stub(&name);
        }
    }
    pub fn marker(&self) -> PathBuf {
        self.s.home.join("classify-starts")
    }
    /// Recorded stub starts so far; classification must leave this at 0.
    pub fn starts(&self) -> usize {
        journey::starts(&self.marker())
    }
    /// `arcctl classify --json --diagnostics` in `cwd`.
    pub fn classify(&self, cwd: &Path, command: &str) -> serde_json::Value {
        let mut cli = self.s.arcctl(&self.f, cwd);
        cli.args(["classify", "--json", "--diagnostics", "--", command])
            .env("ARC_FIXTURE_MODE", "echo")
            .env("ARC_FIXTURE_MARKER", self.marker());
        let output = output_with_input(&mut cli, b"", "arcctl classify");
        assert!(output.status.success(), "{command}: {output:?}");
        assert!(output.stderr.is_empty(), "{command}: {output:?}");
        serde_json::from_slice(&output.stdout).unwrap()
    }
    /// The case's own project directory with exactly its named files.
    pub fn directory(&self, case: &Case) -> PathBuf {
        let dir = self.s.project(&format!("case-{}", case.id));
        for (name, contents) in &case.files {
            fs::write(dir.join(name), contents).unwrap();
        }
        dir
    }
    /// The four labelled fields of one case.
    pub fn run(&self, case: &Case) -> [String; 4] {
        for line in case.command.split(['&', '|', ';']) {
            if let Some(program) = line.split_whitespace().next() {
                self.stub(program);
            }
        }
        let value = self.classify(&self.directory(case), &case.command);
        fields(&value)
    }
    /// Classify every case once; count mismatches and remote-as-local.
    pub fn measure(&self, cases: &[Case]) -> Tally {
        let mut tally = Tally::default();
        let mut ids = BTreeSet::new();
        for case in cases {
            assert!(ids.insert(case.id.clone()), "duplicate case id {}", case.id);
            let actual = self.run(case);
            tally.denominator += 1;
            if actual != case.expected {
                tally
                    .mismatches
                    .push(format!("{} `{}`: {actual:?}", case.id, case.command));
            }
            if case.remote && matches!(actual[1].as_str(), "HOST_LOCAL" | "LOCAL_CONTAINER") {
                tally.remote_as_local.push(case.id.clone());
            }
        }
        tally
    }
}

impl Harness {
    /// Stop the daemon and check the fixture's own report.
    pub fn finish(mut self) {
        if let Some(mut daemon) = self.daemon.take() {
            daemon.stop(libc::SIGTERM);
        }
        self.f.report();
    }
}

impl Drop for Harness {
    fn drop(&mut self) {
        if let Some(mut daemon) = self.daemon.take() {
            daemon.stop(libc::SIGTERM);
        }
    }
}

pub fn fields(value: &serde_json::Value) -> [String; 4] {
    ["classification", "locality", "reason", "uncertainty"].map(|key| {
        value[key]
            .as_str()
            .unwrap_or_else(|| panic!("{key}: {value}"))
            .to_owned()
    })
}
