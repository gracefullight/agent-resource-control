//! Dev-server and watch commands on the hook route (TRF-019; SRS §8.1
//! L649-650, §9.11 L991).
//!
//! Registered from `hooks.rs`, beside the Test literals. Each literal is a
//! form of `closing.md` TRF-019 items 1-8, rewritten, as an exact whole
//! command, to one `<arcctl> hook-exec -- <command>` child whose argv
//! `hook-exec` accepts; that child is classified DEV_SERVER or WATCH and
//! holds a long lease, never a short-job window. Every other source and argv
//! keeps today's behaviour. The hook resolves and launches nothing and emits
//! no approval decision.
use super::{HookContext, VerifiedSurface};
use std::ffi::{OsStr, OsString};

/// Whole long-running commands managed through the hook, one argv each.
const LITERALS: &[&[&str]] = &[
    &["vite"],
    &["vite", "dev"],
    &["vite", "serve"],
    &["next", "dev"],
    &["webpack", "serve"],
    &["webpack", "--watch"],
    &["webpack", "-w"],
    &["tsc", "--watch"],
    &["tsc", "-w"],
    &["cargo", "watch", "-x", "check"],
];

/// Long-running argv accepted by `hook-exec` beside the existing literals.
pub(super) fn literal_argv(argv: &[OsString]) -> bool {
    LITERALS.iter().any(|literal| {
        argv.len() == literal.len()
            && argv
                .iter()
                .zip(literal.iter())
                .all(|(word, expected)| word.as_os_str() == OsStr::new(expected))
    })
}

/// The one-child rewrite of a long-running literal, or `None`.
pub(super) fn rewrite(
    command: &str,
    context: &HookContext,
    surface: Option<&VerifiedSurface>,
) -> Option<String> {
    if !LITERALS.iter().any(|literal| literal.join(" ") == command) {
        return None;
    }
    surface?;
    let executable = context.executable.as_deref()?;
    if !executable.is_absolute() || !super::is_executable(executable) {
        return None;
    }
    let quoted = format!("'{}'", executable.to_str()?.replace('\'', "'\\''"));
    Some(format!("{quoted} hook-exec -- {command}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_long_running_literal_is_one_accepted_child_and_other_sources_are_left_alone() {
        let executable = std::env::current_exe().unwrap();
        let context = HookContext {
            executable: Some(executable.clone()),
        };
        let surface = VerifiedSurface;
        for literal in LITERALS {
            let source = literal.join(" ");
            let expected = format!(
                "'{}' hook-exec -- {source}",
                executable.to_str().unwrap().replace('\'', "'\\''")
            );
            assert_eq!(
                super::super::rewrite_literal(&source, &context, Some(&surface)).as_deref(),
                Some(expected.as_str())
            );
            let argv: Vec<OsString> = literal.iter().map(OsString::from).collect();
            assert!(super::super::literal_argv(&argv), "{literal:?}");
            assert_eq!(rewrite(&source, &context, None), None);
            let unusable = HookContext { executable: None };
            assert_eq!(rewrite(&source, &unusable, Some(&surface)), None);
        }
        for source in [
            "vite build",
            "vite --port 3000",
            "vite  dev",
            "tsc -w --noEmit",
            "next dev > dev.log",
            "/usr/local/bin/vite",
            "cargo watch",
        ] {
            assert_eq!(rewrite(source, &context, Some(&surface)), None, "{source}");
        }
    }
}
