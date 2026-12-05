use crate::{
    budget::Budget,
    registry::{Context, Registry},
    scripts::cache::ProjectFile,
    AnalysisStats, Classification, Reason, MAX_INPUT_BYTES, MAX_TOKENS,
};
use std::ffi::OsString;

/// Analyze native arguments directly; no shell interpretation or executable lookup.
pub fn classify_argv(argv: &[OsString]) -> Classification {
    analyze_argv(argv).0
}
pub fn analyze_argv(argv: &[OsString]) -> (Classification, AnalysisStats) {
    analyze_argv_in(&crate::registry::DEFAULT, argv, &[])
}

pub(crate) fn analyze_argv_in(
    registry: &Registry<'_>,
    argv: &[OsString],
    files: &[ProjectFile],
) -> (Classification, AnalysisStats) {
    let mut budget = Budget::default();
    let result = (|| {
        if argv.len() > MAX_TOKENS {
            return Err(Reason::TokenLimit);
        }
        let mut bytes = 0usize;
        let mut words = Vec::with_capacity(argv.len());
        for arg in argv {
            bytes = bytes
                .checked_add(arg.as_encoded_bytes().len())
                .ok_or(Reason::InputLimit)?;
            if bytes > MAX_INPUT_BYTES {
                return Err(Reason::InputLimit);
            }
            budget.token()?;
            budget.charge(1 + arg.as_encoded_bytes().len())?;
            let word = arg.to_str().ok_or(Reason::UnsupportedSyntax)?;
            if word.contains('\0') {
                return Err(Reason::UnsupportedSyntax);
            }
            words.push(word.to_owned());
        }
        if words.is_empty() || words[0].is_empty() {
            return Err(Reason::EmptyCommand);
        }
        budget.invocation()?;
        crate::registry::leaf(
            &words,
            &mut Context {
                budget: &mut budget,
                registry,
                endpoint: None,
                files,
                depth: 0,
            },
        )
    })();
    (result.unwrap_or_else(Classification::unknown), budget)
}
