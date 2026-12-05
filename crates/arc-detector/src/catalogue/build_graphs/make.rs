//! A static subset of GNU Make's rule language (DET-010; SRS L698).
//!
//! Accepted: explicit rules `targets: prerequisites`, tab-prefixed recipe
//! lines (with the `@`, `-` and `+` prefixes), comments, blank lines and the
//! `.PHONY` special target. Everything that can change which rules exist or
//! what a recipe runs is refused for the whole file, because it applies to
//! every goal:
//! - any `$` (variable reference, function call or `$(shell …)`) and any
//!   assignment or conditional: UNRESOLVED_EXPANSION;
//! - `include` and its variants, pattern and double-colon rules, inline
//!   `;` recipes, order-only prerequisites, other special targets, line
//!   continuations, duplicate targets and a recipe line outside a rule:
//!   UNRESOLVED_SCRIPT.
//!
//! A prerequisite that is not a declared target could be built by an
//! implicit rule this subset does not model, so tracing refuses it.
use super::graph::{charge_line, plain_name, recipe_body, Graph};
use crate::{registry::Context, Reason};

/// Directives that evaluate variables, conditions or exports.
const EXPANDING: &[&str] = &[
    "ifeq", "ifneq", "ifdef", "ifndef", "else", "endif", "define", "endef", "export", "unexport",
    "override", "undefine", "private", "vpath", "load",
];
/// Directives that read other makefiles.
const INCLUDING: &[&str] = &["include", "-include", "sinclude"];

pub(super) fn parse(text: &str, cx: &mut Context<'_>) -> Result<Graph, Reason> {
    let mut graph = Graph::default();
    let mut current: Option<Vec<usize>> = None;
    for raw in text.split('\n') {
        charge_line(raw, cx)?;
        let line = raw.strip_suffix('\r').unwrap_or(raw);
        if line.ends_with('\\') {
            return Err(Reason::UnresolvedScript);
        }
        if let Some(recipe) = line.strip_prefix('\t') {
            let body = recipe_body(recipe);
            if body.is_empty() || body.starts_with('#') {
                continue;
            }
            let Some(targets) = &current else {
                return Err(Reason::UnresolvedScript);
            };
            if body.contains('$') {
                return Err(Reason::UnresolvedExpansion);
            }
            for &target in targets {
                graph.nodes[target].recipe.push(body.to_owned());
            }
            continue;
        }
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        if trimmed.contains('$') {
            return Err(Reason::UnresolvedExpansion);
        }
        let first = trimmed.split_whitespace().next().unwrap_or_default();
        if cx.one_of(first, INCLUDING)? {
            return Err(Reason::UnresolvedScript);
        }
        if cx.one_of(first, EXPANDING)? || trimmed.contains('=') {
            return Err(Reason::UnresolvedExpansion);
        }
        current = rule(trimmed, &mut graph)?;
    }
    Ok(graph)
}

/// One rule line; `None` for `.PHONY`, which declares no recipe.
fn rule(line: &str, graph: &mut Graph) -> Result<Option<Vec<usize>>, Reason> {
    let (targets, prerequisites) = line.split_once(':').ok_or(Reason::UnresolvedScript)?;
    if prerequisites.starts_with(':')
        || prerequisites.contains([':', ';', '|', '%'])
        || targets.contains('%')
    {
        return Err(Reason::UnresolvedScript);
    }
    let names: Vec<&str> = targets.split_whitespace().collect();
    let deps: Vec<String> = prerequisites
        .split_whitespace()
        .map(str::to_owned)
        .collect();
    let mut plain = names.iter().copied().chain(deps.iter().map(String::as_str));
    if names.is_empty() || !plain.all(plain_name) {
        return Err(Reason::UnresolvedScript);
    }
    if names.iter().any(|name| name.starts_with('.')) {
        return if names == [".PHONY"] {
            Ok(None)
        } else {
            Err(Reason::UnresolvedScript)
        };
    }
    let mut added = Vec::with_capacity(names.len());
    for name in names {
        added.push(graph.add(name, deps.clone())?);
    }
    Ok(Some(added))
}
