//! A static subset of Task's `Taskfile.yml` (DET-010; SRS L698).
//!
//! Accepted YAML, space-indented only:
//! ```yaml
//! version: '3'
//! tasks:
//!   build:
//!     desc: any scalar
//!     deps: [lint]        # or a block list of task names
//!     cmds:
//!       - go build ./...  # plain, single- or double-quoted scalars
//! ```
//! Refused for the whole file:
//! - any `$` or `{{` template and the `vars`, `env` and `dotenv` keys:
//!   UNRESOLVED_EXPANSION;
//! - `includes`, every other top-level or task key (`dir`, `sources`,
//!   `status`, `preconditions`, `platforms`, …), mapping or block-scalar
//!   list items (`- task: …`, `- |`), shorthand task values, tabs, inline
//!   comments and duplicate tasks: UNRESOLVED_SCRIPT.
use super::graph::{charge_line, plain_name, Graph};
use crate::{registry::Context, Reason};

const EXPANDING: &[&str] = &["vars", "env", "dotenv"];

#[derive(Clone, Copy, PartialEq, Eq)]
enum List {
    Cmds,
    Deps,
}

#[derive(Default)]
struct Indents {
    task: Option<usize>,
    key: Option<usize>,
}

/// The same indentation at every level, or a refusal.
fn level(slot: &mut Option<usize>, indent: usize) -> Result<(), Reason> {
    match *slot {
        None => {
            *slot = Some(indent);
            Ok(())
        }
        Some(expected) if expected == indent => Ok(()),
        Some(_) => Err(Reason::UnresolvedScript),
    }
}

pub(super) fn parse(text: &str, cx: &mut Context<'_>) -> Result<Graph, Reason> {
    let mut graph = Graph::default();
    let mut in_tasks = false;
    let mut indents = Indents::default();
    let mut task: Option<usize> = None;
    let mut list: Option<List> = None;
    for raw in text.split('\n') {
        charge_line(raw, cx)?;
        let line = raw.strip_suffix('\r').unwrap_or(raw).trim_end();
        let content = line.trim_start_matches(' ');
        let indent = line.len() - content.len();
        if content.is_empty() || content.starts_with('#') {
            continue;
        }
        if line.contains('\t') || content.starts_with("---") {
            return Err(Reason::UnresolvedScript);
        }
        if line.contains('$') || line.contains("{{") {
            return Err(Reason::UnresolvedExpansion);
        }
        if indent == 0 {
            let (key, value) = mapping(content)?;
            if cx.one_of(key, EXPANDING)? {
                return Err(Reason::UnresolvedExpansion);
            }
            in_tasks = cx.eq(key, "tasks")?;
            if !(in_tasks && value.is_empty() || cx.eq(key, "version")? && !value.is_empty()) {
                return Err(Reason::UnresolvedScript);
            }
            (task, list) = (None, None);
            continue;
        }
        if !in_tasks {
            return Err(Reason::UnresolvedScript);
        }
        if let Some(item) = content.strip_prefix("- ") {
            let (Some(at), Some(kind)) = (task, list) else {
                return Err(Reason::UnresolvedScript);
            };
            if indent < indents.key.unwrap_or(usize::MAX) {
                return Err(Reason::UnresolvedScript);
            }
            let item = scalar(item)?;
            match kind {
                List::Cmds => graph.nodes[at].recipe.push(item),
                List::Deps => graph.nodes[at].deps.push(item),
            }
            continue;
        }
        let (key, value) = mapping(content)?;
        if indents.task.is_none_or(|t| indent == t) {
            level(&mut indents.task, indent)?;
            if !value.is_empty() || !plain_name(key) || key.contains('/') {
                return Err(Reason::UnresolvedScript);
            }
            (task, list) = (Some(graph.add(key, Vec::new())?), None);
            continue;
        }
        let Some(at) = task else {
            return Err(Reason::UnresolvedScript);
        };
        if indent <= indents.task.unwrap_or(0) {
            return Err(Reason::UnresolvedScript);
        }
        level(&mut indents.key, indent)?;
        list = None;
        if cx.one_of(key, EXPANDING)? {
            return Err(Reason::UnresolvedExpansion);
        }
        let described = cx.one_of(key, &["desc", "summary"])?;
        if cx.eq(key, "cmds")? && value.is_empty() {
            list = Some(List::Cmds);
        } else if cx.eq(key, "deps")? && value.is_empty() {
            list = Some(List::Deps);
        } else if cx.eq(key, "deps")? {
            graph.nodes[at].deps.extend(flow(value)?);
        } else if !described {
            return Err(Reason::UnresolvedScript);
        }
    }
    Ok(graph)
}

/// `key: value` with a plain key.
fn mapping(content: &str) -> Result<(&str, &str), Reason> {
    let (key, value) = content.split_once(':').ok_or(Reason::UnresolvedScript)?;
    if key.is_empty()
        || key.contains([' ', '"', '\''])
        || !(value.is_empty() || value.starts_with(' '))
    {
        return Err(Reason::UnresolvedScript);
    }
    let value = value.trim();
    if value.contains(" #") {
        return Err(Reason::UnresolvedScript);
    }
    Ok((key, value))
}

/// A flow list of task names: `[a, b]`.
fn flow(value: &str) -> Result<Vec<String>, Reason> {
    let inner = value
        .strip_prefix('[')
        .and_then(|v| v.strip_suffix(']'))
        .ok_or(Reason::UnresolvedScript)?;
    let mut names = Vec::new();
    for part in inner.split(',') {
        let name = part.trim();
        if name.is_empty() && names.is_empty() && inner.trim().is_empty() {
            break;
        }
        if !plain_name(name) {
            return Err(Reason::UnresolvedScript);
        }
        names.push(name.to_owned());
    }
    Ok(names)
}

/// One list item: a plain, single-quoted or double-quoted scalar.
fn scalar(item: &str) -> Result<String, Reason> {
    let item = item.trim();
    if let Some(inner) = item.strip_prefix('\'').and_then(|v| v.strip_suffix('\'')) {
        if inner.replace("''", "").contains('\'') {
            return Err(Reason::UnresolvedScript);
        }
        return Ok(inner.replace("''", "'"));
    }
    if let Some(inner) = item.strip_prefix('"').and_then(|v| v.strip_suffix('"')) {
        if inner.contains(['"', '\\']) {
            return Err(Reason::UnresolvedScript);
        }
        return Ok(inner.to_owned());
    }
    let mapping = item.contains(": ") || item.ends_with(':');
    if item.is_empty()
        || mapping
        || item.contains(" #")
        || item.starts_with([
            '[', '{', '&', '*', '!', '|', '>', '%', '@', '`', '"', '\'', '-', '?',
        ])
    {
        return Err(Reason::UnresolvedScript);
    }
    Ok(item.to_owned())
}
