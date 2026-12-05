//! A closed option grammar for one-shot tool invocations (lane C).
//!
//! A form is accepted only when every word is a listed flag, a listed
//! option with one value, an operand the tool allows, or, where the tool
//! forwards them, the words after `--`. Watch, serve, interactive, help and
//! every unlisted option are therefore never a recognized leaf: an option
//! this grammar does not know could change what the tool does.
use crate::{registry::Context, Classification, JobClass, Reason};

/// Which operands (non-option words) a tool accepts.
#[derive(Clone, Copy)]
pub(super) enum Operands {
    None,
    /// Any number of paths, globs or filters.
    Any,
    /// At least one.
    Some,
    /// Only path-like words (holding `/` or `.`), so a subcommand name such
    /// as `serve` or `watch` is never taken for an entry point.
    Paths,
}

pub(super) struct Grammar {
    /// Options without a value; `--flag=value` is not accepted.
    pub flags: &'static [&'static str],
    /// Options with exactly one value, as `--key value` or `--key=value`.
    pub values: &'static [&'static str],
    /// Option prefixes whose remainder is the value (`--external:react`).
    pub prefixes: &'static [&'static str],
    pub operands: Operands,
    /// Values only as `--key=value`: the tool reads a separated word as an
    /// operand (esbuild).
    pub assigned_only: bool,
    /// Words after `--` are forwarded to the tool's own commands (tox, nox).
    pub passthrough: bool,
}

impl Grammar {
    pub(super) const fn new(
        flags: &'static [&'static str],
        values: &'static [&'static str],
        operands: Operands,
    ) -> Self {
        Self {
            flags,
            values,
            prefixes: &[],
            operands,
            assigned_only: false,
            passthrough: false,
        }
    }

    /// Whether `words` (the arguments after the program and its claimed
    /// subcommand) are one supported invocation.
    pub(super) fn accepts(&self, words: &[String]) -> bool {
        let (mut index, mut operands) = (0, 0usize);
        while let Some(word) = words.get(index) {
            if word.is_empty() {
                return false;
            }
            if word == "--" {
                return self.passthrough && self.operands_fit(operands);
            }
            if !word.starts_with('-') || word == "-" {
                if word == "-" || !self.operand(word) {
                    return false;
                }
                operands += 1;
                index += 1;
                continue;
            }
            let (key, assigned) = word
                .split_once('=')
                .map_or((word.as_str(), None), |(key, value)| (key, Some(value)));
            if self.flags.contains(&key) && assigned.is_none() {
                index += 1;
                continue;
            }
            if self
                .prefixes
                .iter()
                .any(|prefix| word.len() > prefix.len() && word.starts_with(prefix))
            {
                index += 1;
                continue;
            }
            if !self.values.contains(&key) {
                return false;
            }
            let value = match assigned {
                Some(value) => value,
                None if self.assigned_only => return false,
                None => {
                    index += 1;
                    match words.get(index) {
                        Some(value) => value.as_str(),
                        None => return false,
                    }
                }
            };
            if value.is_empty() || value.starts_with('-') {
                return false;
            }
            index += 1;
        }
        self.operands_fit(operands)
    }

    fn operand(&self, word: &str) -> bool {
        match self.operands {
            Operands::None => false,
            Operands::Any | Operands::Some => true,
            Operands::Paths => word.contains(['/', '.']),
        }
    }

    fn operands_fit(&self, count: usize) -> bool {
        !matches!(self.operands, Operands::Some) || count > 0
    }
}

/// Charge the bounded inspection of `words` before any comparison, as the
/// script-leaf grammar does.
pub(super) fn charge(words: &[String], cx: &mut Context<'_>) -> Result<(), Reason> {
    cx.charge(words.iter().map(|word| 20 + 4 * word.len()).sum())
}

/// The record for an accepted form, or UNKNOWN/UNRESOLVED_COMMAND/OBSERVE.
pub(super) fn decide(accepted: bool, class: JobClass, reason: Reason) -> Classification {
    if accepted {
        Classification::recognized(class, reason)
    } else {
        Classification::unresolved(Reason::UnresolvedCommand)
    }
}
