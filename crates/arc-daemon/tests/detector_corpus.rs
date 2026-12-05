//! DET-015: the fixture-scope misclassification rate (SRS L776, L3090-3101,
//! L3531) over the labelled corpus, through built `arcctl classify` against
//! one real daemon. The corpus is every `detector_corpus/*.json` data file:
//! the existing HOST-tested §8.5 remote and locality cases (`remote.json`),
//! the DET-003 forms already recognized before this catalogue
//! (`existing.json`) and the DET-003/DET-010 catalogue cases of each lane
//! (`lane_*.json`).
//! Classification executes nothing; every named program is a recording stub.
#[path = "detector_corpus/harness.rs"]
mod harness;
#[path = "support/journey.rs"]
mod journey;
#[allow(dead_code)] // The shared fixture also serves unrelated workloads.
#[path = "support/runtime.rs"]
mod runtime;
mod support;

/// Every data file of the corpus, by name.
const DATA: [(&str, &str); 5] = [
    ("remote.json", include_str!("detector_corpus/remote.json")),
    (
        "existing.json",
        include_str!("detector_corpus/existing.json"),
    ),
    ("lane_a.json", include_str!("detector_corpus/lane_a.json")),
    ("lane_b.json", include_str!("detector_corpus/lane_b.json")),
    ("lane_c.json", include_str!("detector_corpus/lane_c.json")),
];

#[test]
fn fixture_scope_misclassification_rate_is_zero() {
    let _serial = support::serial();
    let mut cases = Vec::new();
    for (name, text) in DATA {
        let file = harness::load(text);
        println!("DET-015 corpus {name}: {} cases", file.len());
        cases.extend(file);
    }
    let h = harness::Harness::start();
    let tally = h.measure(&cases);
    let remote = cases.iter().filter(|case| case.remote).count();
    println!(
        "DET-015 fixture-scope misclassification: {} / {}",
        tally.mismatches.len(),
        tally.denominator
    );
    println!(
        "DET-015 remote CI/exec classified local: {} / {remote}",
        tally.remote_as_local.len()
    );
    assert_eq!(tally.denominator, cases.len());
    assert!(remote > 0, "the corpus holds the §8.5 remote cases");
    assert_eq!(
        tally.mismatches,
        Vec::<String>::new(),
        "misclassified cases"
    );
    assert_eq!(
        tally.remote_as_local,
        Vec::<String>::new(),
        "remote cases classified local"
    );
    assert_eq!(h.starts(), 0, "classification started a tool");
    h.finish();
}
