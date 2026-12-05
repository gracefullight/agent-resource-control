//! A static subset of the Justfile language (DET-010; SRS L698).
//!
//! Accepted: recipe headers `name: dependencies` (optionally `@name`),
//! indented linewise recipe bodies (with the `@` and `-` line prefixes),
//! comments and blank lines. Refused for the whole file:
//! - any `$`, `{{` interpolation, assignment, `set` or `export` setting and
//!   recipe parameter: UNRESOLVED_EXPANSION;
//! - `import`, `mod` and `alias`, attributes, dependency arguments and
//!   subsequent dependencies, shebang bodies, duplicate recipes and a body
//!   line outside a recipe: UNRESOLVED_SCRIPT.
use super::graph::{charge_line, plain_name, recipe_body, Graph};
use crate::{registry::Context, Reason};

const SETTINGS: &[&str] = &["set", "export", "unexport"];
const MODULES: &[&str] = &["import", "mod", "alias"];

pub(super) fn parse(text: &str, cx: &mut Context<'_>) -> Result<Graph, Reason> {
    let mut graph = Graph::default();
    // The recipe being read and whether its body has a line yet.
    let mut current: Option<(usize, bool)> = None;
    for raw in text.split('\n') {
        charge_line(raw, cx)?;
        let line = raw.strip_suffix('\r').unwrap_or(raw);
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if trimmed.contains('$') || trimmed.contains("{{") {
            return Err(Reason::UnresolvedExpansion);
        }
        if line.starts_with([' ', '\t']) {
            let Some((recipe, started)) = current.as_mut() else {
                return Err(Reason::UnresolvedScript);
            };
            if !*started && trimmed.starts_with("#!") {
                return Err(Reason::UnresolvedScript);
            }
            *started = true;
            if line.ends_with('\\') {
                return Err(Reason::UnresolvedScript);
            }
            let body = recipe_body(trimmed);
            if !body.is_empty() && !body.starts_with('#') {
                graph.nodes[*recipe].recipe.push(body.to_owned());
            }
            continue;
        }
        current = None;
        if trimmed.starts_with('#') {
            continue;
        }
        if trimmed.starts_with('[') {
            return Err(Reason::UnresolvedScript);
        }
        let first = trimmed.split_whitespace().next().unwrap_or_default();
        if cx.one_of(first, SETTINGS)? || trimmed.contains('=') {
            return Err(Reason::UnresolvedExpansion);
        }
        if cx.one_of(first, MODULES)? {
            return Err(Reason::UnresolvedScript);
        }
        current = Some((header(trimmed, &mut graph)?, false));
    }
    Ok(graph)
}

/// `[@]name: dependencies`; any word between the name and `:` is a
/// parameter, whose value comes from the command line.
fn header(line: &str, graph: &mut Graph) -> Result<usize, Reason> {
    let (head, deps) = line.split_once(':').ok_or(Reason::UnresolvedScript)?;
    let mut words = head.split_whitespace();
    let name = words.next().ok_or(Reason::UnresolvedScript)?;
    let name = name.strip_prefix('@').unwrap_or(name);
    if words.next().is_some() {
        return Err(Reason::UnresolvedExpansion);
    }
    if deps.contains(['(', ')', '&', ':', '#']) {
        return Err(Reason::UnresolvedScript);
    }
    let deps: Vec<String> = deps.split_whitespace().map(str::to_owned).collect();
    if !std::iter::once(name)
        .chain(deps.iter().map(String::as_str))
        .all(|n| plain_name(n) && !n.contains(['.', '/']))
    {
        return Err(Reason::UnresolvedScript);
    }
    graph.add(name, deps)
}
