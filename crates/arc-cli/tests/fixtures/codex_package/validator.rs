//! An independent validator for the pinned Codex public-package layout
//! (contract.md D4). It encodes the documented allowed key set directly
//! and shares no code with the generator, so an injected hook fails it.
//!
//! Sources, retrieved 2026-11-27 through oma-search (fetch route):
//! - https://developers.openai.com/codex/plugins/build, "Plugin structure"
//!   and "Bundled MCP servers and lifecycle hooks": root `plugin.json`
//!   declares the Agent Plugins schema; skills are discovered from root
//!   `skills/`; hooks come from `extensions.com.openai.hooks` or, by
//!   default, `hooks/hooks.json`; legacy hooks live in
//!   `.codex-plugin/plugin.json`.
//! - https://developers.openai.com/plugins/deploy/submission, "Manifest
//!   fields": root keys `$schema`, `name` (at most 64 characters), `version`,
//!   `description` (at most 4000), `author` (`name`, `email`, `url`),
//!   `homepage`, `repository`, `license`, `keywords` (at most 25),
//!   `extensions`; `extensions.com.openai` holds `interface`, `id`,
//!   `onboardingSkill`, `review` and `publication`. "Remove lifecycle hooks
//!   before public directory submission"; packages with `apps` cannot be
//!   submitted.
use serde_json::Value;
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};

pub const SCHEMA: &str = "https://agent-plugins.org/schemas/1.0.0/plugin.schema.json";
pub const ROOT_KEYS: [&str; 10] = [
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
/// Local-control keys that must not appear at any depth of any JSON file.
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

/// Every entry below `root`, by relative path: file bytes, `None` for a
/// directory, or the link target for a symlink. Symlinks are not followed.
pub fn tree(root: &Path) -> BTreeMap<PathBuf, Entry> {
    let mut entries = BTreeMap::new();
    collect(root, Path::new(""), &mut entries);
    entries
}

#[derive(Debug, PartialEq, Eq)]
pub enum Entry {
    File(Vec<u8>),
    Directory,
    Symlink(PathBuf),
}

fn collect(root: &Path, relative: &Path, entries: &mut BTreeMap<PathBuf, Entry>) {
    for entry in fs::read_dir(root.join(relative)).unwrap() {
        let entry = entry.unwrap();
        let path = relative.join(entry.file_name());
        let kind = entry.file_type().unwrap();
        if kind.is_symlink() {
            entries.insert(path, Entry::Symlink(fs::read_link(entry.path()).unwrap()));
        } else if kind.is_dir() {
            entries.insert(path.clone(), Entry::Directory);
            collect(root, &path, entries);
        } else {
            entries.insert(path, Entry::File(fs::read(entry.path()).unwrap()));
        }
    }
}

/// Validate a package root against the pinned layout and key set.
pub fn validate(root: &Path) -> Result<(), String> {
    let entries = tree(root);
    if !entries.contains_key(Path::new("plugin.json")) {
        return Err("missing root plugin.json".into());
    }
    for (path, entry) in &entries {
        let parts: Vec<&str> = path.iter().map(|part| part.to_str().unwrap()).collect();
        if parts
            .iter()
            .any(|part| *part == "hooks" || *part == "hooks.json")
        {
            return Err(format!("hook path {}", path.display()));
        }
        match (parts.as_slice(), entry) {
            (["plugin.json"], Entry::File(bytes)) => manifest(bytes)?,
            (["skills"], Entry::Directory) | (["skills", _], Entry::Directory) => {}
            (["skills", name, "SKILL.md"], Entry::File(bytes)) => skill(name, bytes)?,
            _ => return Err(format!("outside the pinned layout: {}", path.display())),
        }
        if let Entry::File(bytes) = entry {
            let text = String::from_utf8_lossy(bytes);
            if let Some(found) = LOCAL_HOOK_TEXT.iter().find(|item| text.contains(**item)) {
                return Err(format!(
                    "{} holds local hook text {found:?}",
                    path.display()
                ));
            }
        }
    }
    Ok(())
}

fn manifest(bytes: &[u8]) -> Result<(), String> {
    let value: Value =
        serde_json::from_slice(bytes).map_err(|error| format!("plugin.json: {error}"))?;
    forbidden_keys(&value, "plugin.json")?;
    let root = value.as_object().ok_or("plugin.json is not an object")?;
    only(root.keys(), &ROOT_KEYS, "plugin.json")?;
    if root.get("$schema").and_then(Value::as_str) != Some(SCHEMA) {
        return Err("plugin.json $schema is not the Agent Plugins schema".into());
    }
    let name = root.get("name").and_then(Value::as_str).ok_or("name")?;
    let kebab = name.split('-').all(|part| {
        !part.is_empty()
            && part
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
    });
    if !kebab || name.len() > 64 {
        return Err(format!(
            "name {name:?} is not lowercase kebab-case of at most 64"
        ));
    }
    if let Some(version) = root.get("version") {
        let version = version.as_str().ok_or("version is not a string")?;
        let parts: Vec<_> = version.split('.').collect();
        if parts.len() != 3
            || parts
                .iter()
                .any(|p| p.is_empty() || !p.bytes().all(|b| b.is_ascii_digit()))
        {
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
    let mut keys = Vec::new();
    for line in front.lines() {
        let (key, value) = line
            .split_once(": ")
            .ok_or("front matter line is not key: value")?;
        keys.push(key.to_owned());
        if key == "name" && value != directory {
            return Err(format!("skill name {value:?} differs from its directory"));
        }
    }
    only(keys.iter(), &SKILL_KEYS, "SKILL.md front matter")
}

fn only<'a>(
    keys: impl Iterator<Item = &'a String>,
    allowed: &[&str],
    at: &str,
) -> Result<(), String> {
    for key in keys {
        if !allowed.contains(&key.as_str()) {
            return Err(format!("{at} has undocumented key {key:?}"));
        }
    }
    Ok(())
}

fn forbidden_keys(value: &Value, at: &str) -> Result<(), String> {
    match value {
        Value::Object(map) => {
            for (key, value) in map {
                if FORBIDDEN_KEYS.contains(&key.as_str()) {
                    return Err(format!("{at} has local-control key {key:?}"));
                }
                forbidden_keys(value, at)?;
            }
        }
        Value::Array(items) => {
            for item in items {
                forbidden_keys(item, at)?;
            }
        }
        _ => {}
    }
    Ok(())
}
