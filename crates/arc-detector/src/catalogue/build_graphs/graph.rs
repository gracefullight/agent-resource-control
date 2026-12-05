//! The static target graph shared by the Make, Just and Task recognizers
//! (DET-010; SRS §8.4 L707-L711).
//!
//! A parser turns the captured project file into named nodes, each with its
//! prerequisites (in order) and its recipe lines. Tracing visits the
//! requested goals depth first: every prerequisite before its dependant's
//! recipe, each node at most once, exactly as the tools order their work.
//! Each recipe line is classified leaf by leaf through the core classifier
//! ([`Context::classify_line`]) and the leaves are combined as a shell
//! compound ([`Context::aggregate`]). A missing goal or prerequisite, a
//! cycle or an empty trace is UNRESOLVED_SCRIPT; more than
//! [`MAX_GRAPH_EDGES`] traversed prerequisite edges is INVOCATION_LIMIT.
//! Nothing is executed and no file other than the captured one is read.
use crate::{
    registry::Context,
    scripts::cache::{ProjectFile, ProjectFileKind},
    Classification, Reason,
};

/// The bound on traversed prerequisite edges of one trace.
pub const MAX_GRAPH_EDGES: usize = 128;

/// One target, recipe or task.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Node {
    pub(super) name: String,
    pub(super) deps: Vec<String>,
    pub(super) recipe: Vec<String>,
}

/// A parsed project file: its nodes in declaration order.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(super) struct Graph {
    pub(super) nodes: Vec<Node>,
}

/// How the goal of a bare invocation (`make`, `just`, `task`) is chosen.
#[derive(Debug, Clone, Copy)]
pub(super) enum DefaultGoal {
    /// The first declared node (Make's default goal, Just's first recipe).
    First,
    /// The node of this name (Task's `default`).
    Named(&'static str),
}

/// Parses a project file's text, charging its work to the context.
pub(super) type Parse = fn(&str, &mut Context<'_>) -> Result<Graph, Reason>;

impl Graph {
    pub(super) fn find(&self, name: &str) -> Option<usize> {
        self.nodes.iter().position(|node| node.name == name)
    }
    /// Declare a node; a second declaration of a name is a refusal.
    pub(super) fn add(&mut self, name: &str, deps: Vec<String>) -> Result<usize, Reason> {
        if self.find(name).is_some() {
            return Err(Reason::UnresolvedScript);
        }
        self.nodes.push(Node {
            name: name.to_owned(),
            deps,
            recipe: Vec::new(),
        });
        Ok(self.nodes.len() - 1)
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Visit {
    New,
    Active,
    Done,
}

struct Trace<'g> {
    graph: &'g Graph,
    state: Vec<Visit>,
    edges: usize,
    leaves: Vec<Classification>,
}

impl Trace<'_> {
    fn visit(&mut self, at: usize, cx: &mut Context<'_>) -> Result<(), Reason> {
        match self.state[at] {
            Visit::Done => return Ok(()),
            Visit::Active => return Err(Reason::UnresolvedScript),
            Visit::New => {}
        }
        self.state[at] = Visit::Active;
        let graph = self.graph;
        for dep in &graph.nodes[at].deps {
            self.edges += 1;
            if self.edges > MAX_GRAPH_EDGES {
                return Err(Reason::InvocationLimit);
            }
            cx.charge(1 + dep.len())?;
            let next = graph.find(dep).ok_or(Reason::UnresolvedScript)?;
            self.visit(next, cx)?;
        }
        for line in &graph.nodes[at].recipe {
            let leaves = without_endpoint_facts(cx).classify_line(line)?;
            self.leaves.extend(leaves);
        }
        self.state[at] = Visit::Done;
        Ok(())
    }
}

/// The context recipe leaves are classified in. Endpoint facts are captured
/// for the outer invocation's own program (its argv), never for the recipe
/// lines a graph names, so leaves are classified by the syntax-only core
/// route, as `arcctl exec` classifies an argv without facts. An endpoint
/// the leaf needs proved stays UNKNOWN; a remote CI dispatch stays REMOTE.
/// The result is the same with and without the outer facts.
fn without_endpoint_facts<'c>(cx: &'c mut Context<'_>) -> Context<'c> {
    Context {
        budget: &mut *cx.budget,
        registry: cx.registry,
        endpoint: None,
        files: cx.files,
        depth: cx.depth,
    }
}

/// The goals named on the command line. Options can select another file,
/// directory or mode and are refused; a command-line assignment is a
/// variable and is refused as an expansion.
pub(super) fn goals(args: &[String], cx: &mut Context<'_>) -> Result<Vec<String>, Reason> {
    let mut goals = Vec::with_capacity(args.len());
    for arg in args {
        cx.charge(1 + arg.len())?;
        if arg.starts_with('-') || arg.is_empty() {
            return Err(Reason::UnresolvedScript);
        }
        if arg.contains('=') || arg.contains('$') {
            return Err(Reason::UnresolvedExpansion);
        }
        goals.push(arg.clone());
    }
    Ok(goals)
}

/// Trace `words` (a `make`, `just` or `task` invocation) through the
/// captured project file of `kind`. Without a captured file the program is
/// an unresolved script, as before the registry.
pub(super) fn run(
    words: &[String],
    cx: &mut Context<'_>,
    kind: ProjectFileKind,
    parse: Parse,
    default: DefaultGoal,
) -> Result<Classification, Reason> {
    let goals = goals(words.get(1..).unwrap_or_default(), cx)?;
    let files: &[ProjectFile] = cx.files;
    let file = files
        .iter()
        .find(|file| file.kind == kind)
        .ok_or(Reason::UnresolvedScript)?;
    let graph = parse(&file.contents, cx)?;
    let mut targets = Vec::with_capacity(goals.len().max(1));
    if goals.is_empty() {
        targets.push(match default {
            DefaultGoal::First if !graph.nodes.is_empty() => 0,
            DefaultGoal::First => return Err(Reason::UnresolvedScript),
            DefaultGoal::Named(name) => graph.find(name).ok_or(Reason::UnresolvedScript)?,
        });
    }
    for goal in &goals {
        targets.push(graph.find(goal).ok_or(Reason::UnresolvedScript)?);
    }
    trace(&graph, &targets, cx)
}

/// Visit `targets` in order and aggregate every traced leaf.
pub(super) fn trace(
    graph: &Graph,
    targets: &[usize],
    cx: &mut Context<'_>,
) -> Result<Classification, Reason> {
    let mut trace = Trace {
        graph,
        state: vec![Visit::New; graph.nodes.len()],
        edges: 0,
        leaves: Vec::new(),
    };
    for &target in targets {
        trace.visit(target, cx)?;
    }
    if trace.leaves.is_empty() {
        return Err(Reason::UnresolvedScript);
    }
    cx.aggregate(&trace.leaves)
}

/// Charge one scanned line of a project file.
pub(super) fn charge_line(line: &str, cx: &mut Context<'_>) -> Result<(), Reason> {
    cx.charge(1 + line.len() / 16)
}

/// A plain node name: letters, digits and `_ - . /`, not starting with `-`.
pub(super) fn plain_name(name: &str) -> bool {
    !name.is_empty()
        && !name.starts_with('-')
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.' | b'/'))
}

/// Strip the leading echo/error/force prefixes a recipe line may carry.
pub(super) fn recipe_body(line: &str) -> &str {
    line.trim_start_matches(['@', '-', '+', ' ', '\t'])
}
