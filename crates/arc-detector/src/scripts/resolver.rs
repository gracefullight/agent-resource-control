//! Contextual analysis over a transient metadata port. No I/O or execution.
use super::*;
use crate::{budget::Budget, parser::Parser, JobClass, Locality, Reason, MAX_INPUT_BYTES};
use std::ffi::OsString;

#[path = "workspace.rs"]
pub(crate) mod workspace;

/// The script-leaf grammars, shared with the lane C registry entries so a
/// direct invocation and a package-script leaf accept exactly the same forms.
pub(crate) use super::commands::{biome_check, typecheck, vite_build, vitest};

type Result<T> = std::result::Result<T, (Reason, ScriptIssue)>;
fn syntax(reason: Reason) -> (Reason, ScriptIssue) {
    (
        reason,
        if reason == Reason::UnresolvedExpansion {
            ScriptIssue::Dynamic
        } else {
            ScriptIssue::Unsupported
        },
    )
}
fn unsupported() -> (Reason, ScriptIssue) {
    (Reason::UnresolvedScript, ScriptIssue::Unsupported)
}

/// Analyze an original native Bun invocation. Non-script commands retain the
/// syntax-only API's classification. Counters and snapshots are per invocation.
pub fn analyze_script_argv(
    argv: &[OsString],
    cwd: &Path,
    metadata: &mut impl PackageMetadata,
) -> ScriptResolution {
    analyze_script(argv, cwd, metadata, None)
}

/// Resolve package scripts with the same terminal endpoint decisions used by
/// direct commands. Invalid context never reaches metadata or legacy rules.
pub fn analyze_script_argv_with_context(
    argv: &[OsString],
    cwd: &Path,
    metadata: &mut impl PackageMetadata,
    context: &crate::EndpointContext,
    now_ms: u64,
) -> ScriptResolution {
    analyze_script(argv, cwd, metadata, Some((context, now_ms)))
}

fn analyze_script(
    argv: &[OsString],
    cwd: &Path,
    metadata: &mut impl PackageMetadata,
    context: Option<(&crate::EndpointContext, u64)>,
) -> ScriptResolution {
    let mut graph = Graph {
        source: metadata,
        context,
        context_cwd: cwd,
        result: ScriptResolution {
            classification: Classification::unknown(Reason::UnresolvedScript),
            analysis: Budget::default(),
            metadata: MetadataStats::default(),
            graph_edges: 0,
            packages: Vec::new(),
            issue: None,
            members: Vec::new(),
        },
        active: Vec::new(),
        leaves: Vec::new(),
        runner: argv
            .first()
            .and_then(|p| p.to_str())
            .and_then(workspace::Runner::of),
    };
    let result = if context.is_some_and(|(ctx, now)| !ctx.is_valid_at(now)) {
        Err(syntax(Reason::EndpointAmbiguous))
    } else {
        graph.native(argv, cwd)
    };
    match result {
        Ok(classification) => graph.result.classification = classification,
        Err((reason, issue)) => {
            graph.result.classification = Classification::unknown(reason);
            graph.result.issue = Some(issue);
        }
    }
    graph.result
}

struct Graph<'a, M> {
    source: &'a mut M,
    context: Option<(&'a crate::EndpointContext, u64)>,
    context_cwd: &'a Path,
    result: ScriptResolution,
    active: Vec<(PathBuf, String)>,
    leaves: Vec<Classification>,
    /// The outermost runner: workspace membership is read for its family.
    runner: Option<workspace::Runner>,
}
/// Whether `words` is one of the catalogue's npm, pnpm or Yarn build or test
/// shorthands (lane C, DET-003 items 2-4; SRS L685): `npm run|run-script
/// build|test`, `npm test|t|tst`, `pnpm run build|test`, `pnpm build`,
/// `pnpm test|t|tst`, `yarn run build|test`, `yarn build` and `yarn test`.
/// Only these top-level forms are resolved by their leaves here and claimed
/// by the registry entries of `catalogue::scripts_python`; any other script
/// of these runners keeps its previous route on `arcctl classify` and
/// `arcctl exec`. A script nested in a resolved body keeps any name. Pure
/// syntax: nothing is charged or read.
pub(crate) fn is_runner_shorthand(words: &[String]) -> bool {
    let runner = words
        .first()
        .and_then(|w| Path::new(w).file_name())
        .and_then(|name| name.to_str());
    let word = |at: usize| words.get(at).map(String::as_str);
    match (runner, word(1)) {
        (Some("npm"), Some("run" | "run-script")) | (Some("pnpm" | "yarn"), Some("run")) => {
            matches!(word(2), Some("build" | "test"))
        }
        (Some("npm" | "pnpm"), Some("test" | "t" | "tst")) => true,
        (Some("pnpm" | "yarn"), Some("build")) | (Some("yarn"), Some("test")) => true,
        _ => false,
    }
}

impl<M: PackageMetadata> Graph<'_, M> {
    fn native(&mut self, argv: &[OsString], cwd: &Path) -> Result<Classification> {
        let b = &mut self.result.analysis;
        let mut words = Vec::new();
        let mut bytes = 0usize;
        for arg in argv {
            bytes = bytes
                .checked_add(arg.as_encoded_bytes().len())
                .filter(|n| *n <= MAX_INPUT_BYTES)
                .ok_or_else(|| syntax(Reason::InputLimit))?;
            b.token().map_err(syntax)?;
            b.charge(1 + arg.as_encoded_bytes().len()).map_err(syntax)?;
            let word = arg
                .to_str()
                .filter(|v| !v.contains('\0'))
                .ok_or_else(|| syntax(Reason::UnsupportedSyntax))?;
            words.push(word.to_owned());
        }
        // Workspace fan-out (lane C, `workspace.rs`) of any supported runner.
        if let Some(fan_out) = workspace::parse(&words, cwd, b).map_err(syntax)? {
            b.invocation().map_err(syntax)?;
            self.workspace(cwd, &fan_out, 0)?;
        } else if let Some(call) = if is_runner_shorthand(&words) {
            super::commands::runner_call(&words, cwd, b).map_err(syntax)?
        } else {
            None
        } {
            // A single-package npm, pnpm or Yarn build or test script (lane C).
            b.invocation().map_err(syntax)?;
            return Ok(self.runner_script(argv, &call));
        } else {
            if !super::commands::is_bun(words.first().map(String::as_str).unwrap_or("")) {
                return Ok(self.classify_native(argv));
            }
            let Some(call) = super::commands::script_call(&words, cwd, b).map_err(syntax)? else {
                return Ok(self.classify_native(argv));
            };
            b.invocation().map_err(syntax)?;
            self.script_with(&call.cwd, &call.name, &call.args, call.hooks, 0)?;
        }
        self.leaf_class()
    }
    /// A single-package npm, pnpm or Yarn script (lane C, DET-003 items 2-4).
    /// Only a local single-class result of its leaves replaces the answer the
    /// syntax and endpoint route gives the same argv, which is the daemon's
    /// `arcctl classify` answer. Any other outcome (a refusal, an UNKNOWN or
    /// mixed leaf, a remote leaf) keeps that answer, so `arcctl classify` and
    /// `arcctl exec` agree; a refusal is still reported as the issue.
    fn runner_script(
        &mut self,
        argv: &[OsString],
        call: &super::commands::ScriptCall,
    ) -> Classification {
        let previous = self.classify_native(argv);
        if previous.classification != JobClass::Unknown {
            return previous;
        }
        let resolved = self
            .script_with(&call.cwd, &call.name, &call.args, call.hooks, 0)
            .and_then(|()| self.leaf_class());
        match resolved {
            Ok(class) if class.locality.is_local_compute() => class,
            Ok(_) => previous,
            Err((_, issue)) => {
                self.result.issue = Some(issue);
                previous
            }
        }
    }
    /// The aggregate of the resolved leaves: remote, or one local class.
    fn leaf_class(&mut self) -> Result<Classification> {
        // A script whose one leaf is a dev server or watcher reports that
        // leaf's record (TRF-019); with other leaves it stays unresolved.
        if let [leaf] = self.leaves.as_slice() {
            if crate::long_lease::is_long_lease(leaf) {
                return Ok(*leaf);
            }
        }
        let class = crate::aggregate(&self.leaves, &mut self.result.analysis).map_err(syntax)?;
        if class.locality == Locality::Remote {
            return Ok(class);
        }
        let reason = match class.classification {
            JobClass::Build => Reason::BunScriptBuild,
            JobClass::Test => Reason::BunScriptTest,
            JobClass::Lint => Reason::BunScriptLint,
            JobClass::Typecheck => Reason::BunScriptTypecheck,
            _ => return Err((Reason::UnresolvedCompound, ScriptIssue::Mixed)),
        };
        Ok(Classification::new(class.classification, reason))
    }
    fn classify_native(&self, argv: &[OsString]) -> Classification {
        self.context.map_or_else(
            || crate::classify_argv(argv),
            |(context, now)| crate::classify_argv_with_context(argv, context, now),
        )
    }
    fn edge(&mut self, depth: usize) -> Result<()> {
        self.result.analysis.depth(depth).map_err(syntax)?;
        if self.result.graph_edges >= MAX_GRAPH_EDGES {
            return Err((Reason::InvocationLimit, ScriptIssue::GraphLimit));
        }
        self.result.analysis.charge(1).map_err(syntax)?;
        self.result.graph_edges += 1;
        Ok(())
    }
    fn script(&mut self, cwd: &Path, name: &str, args: &[String], depth: usize) -> Result<()> {
        self.script_with(cwd, name, args, super::commands::Hooks::Run, depth)
    }
    fn script_with(
        &mut self,
        cwd: &Path,
        name: &str,
        args: &[String],
        hooks: super::commands::Hooks,
        depth: usize,
    ) -> Result<()> {
        self.edge(depth)?;
        let package = self
            .source
            .package(cwd, &mut self.result.metadata)
            .map_err(|e| (Reason::UnresolvedScript, ScriptIssue::Metadata(e)))?;
        let identity = (package.package_dir.clone(), name.to_owned());
        if self.active.contains(&identity) {
            return Err((Reason::UnresolvedScript, ScriptIssue::Cycle));
        }
        if !self
            .result
            .packages
            .iter()
            .any(|p| p.package_dir == package.package_dir)
        {
            self.result.packages.push(package.clone());
        }
        let body = package.scripts.get(name).ok_or_else(unsupported)?;
        if hooks == super::commands::Hooks::Refuse
            && (package.scripts.contains_key(&format!("pre{name}"))
                || package.scripts.contains_key(&format!("post{name}")))
        {
            return Err(unsupported());
        }
        self.active.push(identity);
        // Lifecycle bodies are not recursively wrapped in their own pre/post
        // hooks. Only an explicit nested `bun run` starts another lifecycle trio.
        if let Some(pre) = package.scripts.get(&format!("pre{name}")) {
            self.edge(depth + 1)?;
            self.body(pre, &[], &package.package_dir, depth + 1)?;
        }
        self.body(body, args, &package.package_dir, depth)?;
        if let Some(post) = package.scripts.get(&format!("post{name}")) {
            self.edge(depth + 1)?;
            self.body(post, &[], &package.package_dir, depth + 1)?;
        }
        self.active.pop();
        Ok(())
    }
    fn body(&mut self, body: &str, args: &[String], cwd: &Path, depth: usize) -> Result<()> {
        // Bun appends shell-escaped passthrough arguments to the script body,
        // not to every leaf of a compound. Parse precisely that placement.
        let mut length = body.len();
        for arg in args {
            self.result.analysis.charge(1 + arg.len()).map_err(syntax)?;
            let quotes = arg.bytes().filter(|c| *c == b'\'').count();
            length = length
                .checked_add(3 + arg.len() + 3 * quotes)
                .ok_or_else(|| syntax(Reason::InputLimit))?;
        }
        if length > MAX_INPUT_BYTES {
            return Err(syntax(Reason::InputLimit));
        }
        let mut command = String::with_capacity(length);
        command.push_str(body);
        for arg in args {
            command.push_str(" '");
            for c in arg.chars() {
                if c == '\'' {
                    command.push_str("'\\''");
                } else {
                    command.push(c);
                }
            }
            command.push('\'');
        }
        let mut invocations = Vec::new();
        Parser::new(&command)
            .commands(depth, &mut self.result.analysis, &mut invocations)
            .map_err(syntax)?;
        if invocations.is_empty() {
            return Err(unsupported());
        }
        for invocation in invocations {
            if let Some(fan_out) =
                workspace::parse(&invocation.words, cwd, &mut self.result.analysis)
                    .map_err(syntax)?
            {
                self.workspace(cwd, &fan_out, invocation.depth + 1)?;
                continue;
            }
            // A nested call of the outermost npm, pnpm or Yarn runner (lane
            // C); a Bun body keeps its existing grammar and charges.
            let nested = match self.runner {
                Some(
                    workspace::Runner::Npm | workspace::Runner::Pnpm | workspace::Runner::Yarn,
                ) if invocation
                    .words
                    .first()
                    .and_then(|w| workspace::Runner::of(w))
                    == self.runner =>
                {
                    super::commands::runner_call(&invocation.words, cwd, &mut self.result.analysis)
                        .map_err(syntax)?
                }
                _ => None,
            };
            if let Some(call) = nested {
                self.script_with(
                    &call.cwd,
                    &call.name,
                    &call.args,
                    call.hooks,
                    invocation.depth + 1,
                )?;
            } else if let Some(call) =
                super::commands::script_call(&invocation.words, cwd, &mut self.result.analysis)
                    .map_err(syntax)?
            {
                self.script_with(
                    &call.cwd,
                    &call.name,
                    &call.args,
                    call.hooks,
                    invocation.depth + 1,
                )?;
            } else {
                let contextual = if let Some((context, _)) = self.context {
                    crate::locality::recognize(
                        &invocation.words,
                        context,
                        &mut self.result.analysis,
                    )
                    .map_err(syntax)?
                } else {
                    None
                };
                // Endpoint facts describe the caller's cwd. Bun may resolve a
                // parent or nested package with a different repository/config.
                if contextual.is_some() && cwd != self.context_cwd {
                    return Err(unsupported());
                }
                let leaf = match contextual {
                    Some(classification) => classification,
                    None => super::commands::leaf(&invocation.words, &mut self.result.analysis)
                        .map_err(syntax)?,
                };
                if leaf.classification == JobClass::Unknown {
                    return Err(unsupported());
                }
                self.result.analysis.charge(1).map_err(syntax)?;
                self.leaves.push(leaf);
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    struct NoMetadata;
    impl PackageMetadata for NoMetadata {
        fn package(
            &mut self,
            _: &Path,
            _: &mut MetadataStats,
        ) -> std::result::Result<PackageSnapshot, MetadataError> {
            panic!("No I/O at a rejected graph edge")
        }
        fn revalidate(
            &mut self,
            _: &[PackageSnapshot],
            _: &mut MetadataStats,
        ) -> std::result::Result<(), MetadataError> {
            unreachable!()
        }
    }
    #[test]
    fn graph_edge_limit_is_checked_before_traversal_without_committing_an_overrun() {
        // The invocation bound usually wins first for leaf-bearing graphs;
        // independently retain the frozen graph-edge guard for all traversals.
        let mut graph = Graph {
            source: &mut NoMetadata,
            context: None,
            context_cwd: Path::new("."),
            result: ScriptResolution {
                classification: Classification::unknown(Reason::UnresolvedScript),
                analysis: Budget::default(),
                metadata: MetadataStats::default(),
                graph_edges: 0,
                packages: vec![],
                issue: None,
                members: vec![],
            },
            active: vec![],
            leaves: vec![],
            runner: None,
        };
        for _ in 0..MAX_GRAPH_EDGES {
            graph.edge(0).unwrap();
        }
        let before = graph.result.analysis;
        assert_eq!(
            graph.edge(0),
            Err((Reason::InvocationLimit, ScriptIssue::GraphLimit))
        );
        assert_eq!(graph.result.graph_edges, MAX_GRAPH_EDGES);
        assert_eq!(graph.result.analysis, before);
    }
}
