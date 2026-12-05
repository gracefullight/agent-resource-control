//! The documented layout and key set of the hook-free ARC Codex package,
//! checked before ARC installs, updates or removes one.
//!
//! Sources, retrieved 2026-11-27 (see `super::super::codex`):
//! https://developers.openai.com/codex/plugins/build, "Plugin structure":
//! a root `plugin.json` with the Agent Plugins schema and skills under the
//! root `skills/` directory; hooks come from `extensions.com.openai.hooks`
//! or `hooks/hooks.json`. https://developers.openai.com/plugins/deploy/submission,
//! "Manifest fields": the allowed root, `author` and
//! `extensions.com.openai` keys. ARC's package has no hooks (AT-PLG-02),
//! so a hook path, a hook key or ARC's local hook text is refused.
use super::super::registry::PackageFile;
use super::PLUGIN;
use serde_json::Value;

const SCHEMA: &str = "https://agent-plugins.org/schemas/1.0.0/plugin.schema.json";
const ROOT_KEYS: [&str; 10] = [
    "$schema",
    "name",
    "version",
    "description",
    "author",
    "homepage",
    "repository",
    "license",
    "keywords",
    "extensions",
];
const AUTHOR_KEYS: [&str; 3] = ["name", "email", "url"];
const OPENAI_KEYS: [&str; 5] = [
    "interface",
    "id",
    "onboardingSkill",
    "review",
    "publication",
];
const SKILL_KEYS: [&str; 2] = ["name", "description"];
/// Local-control keys that must not appear at any depth.
const FORBIDDEN_KEYS: [&str; 10] = [
    "hooks",
    "apps",
    "lifecycle",
    "PreToolUse",
    "PostToolUse",
    "SessionStart",
    "UserPromptSubmit",
    "Stop",
    "beforeShellExecution",
    "preToolUse",
];
/// Text of the local hook entry `arcctl hooks install codex` writes.
const LOCAL_HOOK_TEXT: [&str; 2] = [" hooks run codex", "# ARC Codex hook"];

fn kebab(name: &str) -> bool {
    name.len() <= 64
        && name.split('-').all(|part| {
            !part.is_empty()
                && part
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
        })
}

/// Validate a package file list against the pinned layout and key set.
pub(super) fn package(files: &[PackageFile]) -> Result<(), String> {
    if !files.iter().any(|(path, _)| path == "plugin.json") {
        return Err("missing root plugin.json".into());
    }
    for (path, bytes) in files {
        let parts: Vec<&str> = path.split('/').collect();
        if parts
            .iter()
            .any(|part| *part == "hooks" || *part == "hooks.json")
        {
            return Err(format!("hook path {path}"));
        }
        match parts.as_slice() {
            ["plugin.json"] => manifest(bytes)?,
            ["skills", name, "SKILL.md"] if kebab(name) => skill(name, bytes)?,
            _ => return Err(format!("{path} is outside the documented layout")),
        }
        let text = String::from_utf8_lossy(bytes);
        if let Some(found) = LOCAL_HOOK_TEXT.iter().find(|item| text.contains(**item)) {
            return Err(format!("{path} holds local hook text {found:?}"));
        }
    }
    Ok(())
}

fn forbidden(value: &Value, file: &str) -> Result<(), String> {
    match value {
        Value::Object(map) => {
            for (key, child) in map {
                if FORBIDDEN_KEYS.contains(&key.as_str()) {
                    return Err(format!("{file} holds the local-control key {key:?}"));
                }
                forbidden(child, file)?;
            }
            Ok(())
        }
        Value::Array(items) => items.iter().try_for_each(|item| forbidden(item, file)),
        _ => Ok(()),
    }
}

fn only<'a>(
    keys: impl Iterator<Item = &'a String>,
    allowed: &[&str],
    at: &str,
) -> Result<(), String> {
    for key in keys {
        if !allowed.contains(&key.as_str()) {
            return Err(format!("{at} has the undocumented key {key:?}"));
        }
    }
    Ok(())
}

fn manifest(bytes: &[u8]) -> Result<(), String> {
    let value: Value =
        serde_json::from_slice(bytes).map_err(|error| format!("plugin.json: {error}"))?;
    forbidden(&value, "plugin.json")?;
    let root = value.as_object().ok_or("plugin.json is not an object")?;
    only(root.keys(), &ROOT_KEYS, "plugin.json")?;
    if root.get("$schema").and_then(Value::as_str) != Some(SCHEMA) {
        return Err("plugin.json $schema is not the Agent Plugins schema".into());
    }
    if root.get("name").and_then(Value::as_str) != Some(PLUGIN) {
        return Err(format!("plugin.json name is not {PLUGIN:?}"));
    }
    if let Some(version) = root.get("version") {
        let version = version.as_str().ok_or("version is not a string")?;
        let parts: Vec<_> = version.split('.').collect();
        let semantic = parts.len() == 3
            && parts
                .iter()
                .all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()));
        if !semantic {
            return Err(format!("version {version:?} is not semantic"));
        }
    }
    if let Some(description) = root.get("description") {
        let text = description.as_str().ok_or("description is not a string")?;
        if text.chars().count() > 4000 {
            return Err("description exceeds 4000 characters".into());
        }
    }
    if let Some(author) = root.get("author") {
        let author = author.as_object().ok_or("author is not an object")?;
        only(author.keys(), &AUTHOR_KEYS, "author")?;
    }
    if let Some(keywords) = root.get("keywords") {
        let keywords = keywords.as_array().ok_or("keywords is not an array")?;
        if keywords.len() > 25 || !keywords.iter().all(Value::is_string) {
            return Err("keywords must be at most 25 strings".into());
        }
    }
    if let Some(extensions) = root.get("extensions") {
        let extensions = extensions
            .as_object()
            .ok_or("extensions is not an object")?;
        only(extensions.keys(), &["com.openai"], "extensions")?;
        if let Some(openai) = extensions.get("com.openai") {
            let openai = openai.as_object().ok_or("com.openai is not an object")?;
            only(openai.keys(), &OPENAI_KEYS, "extensions.com.openai")?;
        }
    }
    Ok(())
}

fn skill(directory: &str, bytes: &[u8]) -> Result<(), String> {
    let text = std::str::from_utf8(bytes).map_err(|_| "SKILL.md is not UTF-8")?;
    let front = text
        .strip_prefix("---\n")
        .and_then(|rest| rest.split_once("\n---\n"))
        .map(|(front, _)| front)
        .ok_or("SKILL.md has no front matter")?;
    let mut name = None;
    for line in front.lines() {
        let (key, value) = line
            .split_once(": ")
            .ok_or_else(|| format!("SKILL.md front matter line {line:?}"))?;
        if !SKILL_KEYS.contains(&key) {
            return Err(format!("SKILL.md has the undocumented key {key:?}"));
        }
        if key == "name" {
            name = Some(value);
        }
    }
    if name != Some(directory) {
        return Err(format!(
            "SKILL.md name does not match its directory {directory:?}"
        ));
    }
    Ok(())
}
