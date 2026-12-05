//! The Codex public package (AT-PLG-02, ADR-013 item 1, R-002 item 1).
//!
//! Pinned layout (contract.md D4): the portable Agent Plugins format that
//! Codex documents at https://developers.openai.com/codex/plugins/build
//! ("Plugin structure", retrieved 2026-11-27), with the field rules of
//! https://developers.openai.com/plugins/deploy/submission ("Manifest
//! fields"). The package is a root `plugin.json` and one skill under the
//! root `skills/` directory, which portable packages discover without a
//! manifest field. It has no `extensions` object, so no
//! `extensions.com.openai.hooks` or `apps`; no `hooks/` directory, which
//! Codex would read by default; and no `.codex-plugin/` overlay. The
//! submission page says to remove lifecycle hooks before public directory
//! submission. Local hooks stay the separate `arcctl hooks install codex`.
//!
//! The bytes depend only on this build: no timestamp, host path, user or
//! environment value.
use serde_json::json;
use std::{fmt::Write as _, fs, path::Path};

/// The plugin identifier: lowercase, single hyphens, at most 64 characters.
const NAME: &str = "arc";
/// The portable manifest schema the documentation requires.
const SCHEMA: &str = "https://agent-plugins.org/schemas/1.0.0/plugin.schema.json";
const SKILL: &str = "arc-managed-exec";

/// The documented summary field. It states ARC's value in one sentence and
/// names the separate, user-trusted local hook path.
const DESCRIPTION: &str = "ARC queues the builds, tests and dev servers that several AI agents \
start at once on your Mac, so they do not overload it, and meters their CPU and memory use per \
agent. This package installs no hooks: local hook integration is the separate, user-trusted \
command `arcctl hooks install codex --scope user`, which prints its consent notice before it \
writes anything.";

const SKILL_DESCRIPTION: &str = "Run builds, tests, lints, type checks, dev servers and \
watchers through ARC with `arcctl exec -- <command>`, so concurrent agents queue instead of \
overloading the Mac.";

const SKILL_BODY: &str = "\
# Run heavy local commands through ARC

ARC is a local governor for the Mac. When several agents build at once it
queues them, so the machine stays responsive, and it records each command's
CPU and memory use.

When `arcctl` is on PATH, run each local build, test, lint, type check, dev
server or watch command through it, with the original arguments unchanged:

    arcctl exec -- <original command and arguments>

For example, `cargo test -p my-crate` becomes
`arcctl exec -- cargo test -p my-crate`. ARC may hold the command until a
build slot is free; it then runs it once and returns its exit status.

Leave these commands unchanged:

- a command that already starts with `arcctl`;
- a command that runs on another machine, such as `ssh` or a remote shell;
- short read-only commands such as `ls`, `cat`, `git status` or `rg`.

If `arcctl` is not installed, run the command as usual.

This skill only gives instructions. It installs no hooks and changes no
settings. Automatic routing through a local Codex hook is a separate,
user-trusted step that the user runs themselves:
`arcctl hooks install codex --scope user`.
";

/// Every generated file as (path relative to the package root, bytes), in
/// write order. Directories are implied by the paths.
pub(super) fn files() -> Vec<(String, Vec<u8>)> {
    let manifest = json!({
        "$schema": SCHEMA,
        "name": NAME,
        "version": env!("CARGO_PKG_VERSION"),
        "description": DESCRIPTION,
        "author": { "name": "ARC" },
        "keywords": ["builds", "macos", "agents", "governor", "metering"],
    });
    let mut manifest = serde_json::to_vec_pretty(&manifest).expect("static manifest");
    manifest.push(b'\n');
    let skill = format!(
        "---\nname: {SKILL}\ndescription: {}\n---\n\n{SKILL_BODY}",
        serde_json::to_string(SKILL_DESCRIPTION).expect("static text")
    );
    vec![
        ("plugin.json".to_owned(), manifest),
        (format!("skills/{SKILL}/SKILL.md"), skill.into_bytes()),
    ]
}

/// An earlier package: a regular `plugin.json` that names the ARC plugin.
pub(super) fn is_earlier_package(out: &Path) -> bool {
    let path = out.join("plugin.json");
    let regular = fs::symlink_metadata(&path).is_ok_and(|metadata| metadata.is_file());
    regular
        && fs::read(&path)
            .ok()
            .and_then(|bytes| serde_json::from_slice::<serde_json::Value>(&bytes).ok())
            .is_some_and(|value| value["name"] == NAME)
}

/// The stdout of `arcctl plugins package codex`.
pub(super) fn written(out: &Path, files: &[(String, Vec<u8>)]) -> String {
    let mut text = format!("Wrote the Codex public package to {}:\n", out.display());
    for (path, _) in files {
        let _ = writeln!(text, "  {path}");
    }
    text.push_str("The package contains no hooks and changes no Codex settings.\n");
    text.push_str(
        "Next step, local hooks: arcctl hooks install codex --scope user (separate and user-trusted; it prints its consent notice first)\n",
    );
    text
}
