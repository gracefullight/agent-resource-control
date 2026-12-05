//! Detector Registry (DET-013; SRS L774 row, L701 and L3212 content).
//!
//! Tool families are looked up through per-family [`Entry`] records. The
//! core families (Go, SwiftPM, CMake/CTest, Cargo, Python, Bun test, Bun
//! scripts and the remote heads) are registered here and keep their frozen
//! recognizers, run in their original order, so their classifications,
//! budget charges and refusals are unchanged. A form a core family leaves
//! UNKNOWN, and every head no core family owns, is offered to the lane
//! entries in [`LANES`] (one slice per lane under [`crate::catalogue`])
//! that claim its head and subcommand key. A family is added by one entry in a lane slice plus its
//! rule tests; this file, `rules.rs`, `native/` and `lib.rs` are not edited.
//! A head that no entry claims stays UNKNOWN/UNRESOLVED_COMMAND/OBSERVE.
//! Recognition is pure: no tool lookup, process, environment or I/O; the
//! only project data is the bounded [`ProjectFile`] bytes the caller passes.
use crate::{
    budget::{Budget, Checked},
    parser::Parser,
    scripts::cache::{ProjectFile, ProjectFileKind},
    AnalysisStats, Classification, EndpointContext, JobClass, Reason,
};
use std::ffi::OsString;

/// One family's recognizer over a complete argv (`words[0]` is the program).
/// `Err` is a refusal reason; it is reported as UNKNOWN/OBSERVE.
pub type Recognize = fn(&[String], &mut Context<'_>) -> Result<Classification, Reason>;

/// One registered tool family.
#[derive(Clone, Copy)]
pub struct Entry {
    /// Stable family id, unique in a registry.
    pub family: &'static str,
    /// Executable basenames the family claims.
    pub heads: &'static [&'static str],
    /// Claimed argument keys after the program; a key of several words
    /// (`"-m build"`) matches that many leading arguments. Empty claims
    /// every form of the heads.
    pub subcommands: &'static [&'static str],
    pub recognize: Recognize,
    /// The reasons this family may return when it recognizes a form.
    pub vocabulary: &'static [Reason],
}

/// Python entry points the core Python TEST grammar owns.
pub const PYTHON_HEADS: &[&str] = &[
    "python",
    "python3",
    "python3.8",
    "python3.9",
    "python3.10",
    "python3.11",
    "python3.12",
    "python3.13",
    "python3.14",
    "python3.15",
];

fn native(words: &[String], cx: &mut Context<'_>) -> Checked<Classification> {
    Ok(crate::native::recognize(words, cx.budget)?
        .unwrap_or_else(|| Classification::unknown(Reason::UnresolvedCommand)))
}
fn python(words: &[String], cx: &mut Context<'_>) -> Checked<Classification> {
    Ok(crate::python::recognize(words, cx.budget)?
        .unwrap_or_else(|| Classification::unknown(Reason::UnresolvedCommand)))
}
fn bun_test(words: &[String], cx: &mut Context<'_>) -> Checked<Classification> {
    crate::rules::recognize_bun_test(words.get(2..).unwrap_or_default(), cx.budget)
}
fn rules(words: &[String], cx: &mut Context<'_>) -> Checked<Classification> {
    crate::rules::recognize(words, cx.budget)
}

const fn core(
    family: &'static str,
    heads: &'static [&'static str],
    subcommands: &'static [&'static str],
    recognize: Recognize,
    vocabulary: &'static [Reason],
) -> Entry {
    Entry {
        family,
        heads,
        subcommands,
        recognize,
        vocabulary,
    }
}

/// The existing recognizers, registered unchanged.
pub const CORE: &[Entry] = &[
    core(
        "go",
        &["go"],
        &["build", "test", "vet"],
        native,
        &[Reason::GoBuild, Reason::GoTest, Reason::GoVet],
    ),
    core(
        "swiftpm",
        &["swift"],
        &["build", "test"],
        native,
        &[Reason::SwiftBuild, Reason::SwiftTest],
    ),
    core(
        "cmake",
        &["cmake"],
        &["--build"],
        native,
        &[Reason::CmakeBuild],
    ),
    core("ctest", &["ctest"], &[], native, &[Reason::Ctest]),
    core(
        "cargo",
        &["cargo"],
        &["build", "test", "clippy", "fmt"],
        rules,
        &[
            Reason::CargoBuild,
            Reason::CargoTest,
            Reason::CargoClippy,
            Reason::CargoFmt,
        ],
    ),
    core("pytest", &["pytest"], &[], python, &[Reason::PythonPytest]),
    core(
        "python",
        PYTHON_HEADS,
        &["-m pytest", "-m unittest"],
        python,
        &[Reason::PythonPytest, Reason::PythonUnittest],
    ),
    core(
        "bun-test",
        &["bun"],
        &["test"],
        bun_test,
        &[Reason::BunTest],
    ),
    // Package scripts resolve through `scripts::resolver` with metadata;
    // the syntax-only route keeps UNRESOLVED_SCRIPT.
    core(
        "bun-scripts",
        &["bun"],
        &["run"],
        rules,
        &[
            Reason::BunScriptBuild,
            Reason::BunScriptTest,
            Reason::BunScriptLint,
            Reason::BunScriptTypecheck,
        ],
    ),
    core(
        "gh",
        &["gh"],
        &["workflow run", "run watch", "run view"],
        rules,
        &[Reason::GhWorkflowRun, Reason::GhRunWatch, Reason::GhRunView],
    ),
    core("ssh", &["ssh"], &[], rules, &[Reason::SshRemoteCommand]),
    core("docker", &["docker", "docker-compose"], &[], rules, &[]),
];

/// A registry: the core families plus lane slices.
#[derive(Clone, Copy)]
pub struct Registry<'a> {
    lanes: &'a [&'a [Entry]],
}

/// The lane slices the default registry consults, in lane order. Each slice
/// is owned by its lane module under [`crate::catalogue`].
pub const LANES: [&[Entry]; 4] = [
    crate::catalogue::native_tools::ENTRIES,
    crate::catalogue::build_graphs::ENTRIES,
    crate::catalogue::scripts_python::ENTRIES,
    crate::catalogue::long_running::ENTRIES,
];

/// The production registry: core families and the four lane slices.
pub static DEFAULT: Registry<'static> = Registry::new(&LANES);

/// The production registry over native argv, with optional endpoint facts
/// and captured project files. Executes nothing.
pub fn analyze_argv_with_project(
    argv: &[OsString],
    context: Option<(&EndpointContext, u64)>,
    files: &[ProjectFile],
) -> (Classification, AnalysisStats) {
    DEFAULT.analyze_argv(argv, context, files)
}

fn basename(program: &str) -> &str {
    program.rsplit('/').next().unwrap_or("")
}

fn key_matches(key: &str, args: &[String]) -> bool {
    key.split(' ')
        .enumerate()
        .all(|(at, part)| args.get(at).map(String::as_str) == Some(part))
}

impl<'a> Registry<'a> {
    pub const fn new(lanes: &'a [&'a [Entry]]) -> Self {
        Self { lanes }
    }
    /// Core entries, then every lane entry in lane order.
    pub fn entries(&self) -> impl Iterator<Item = &Entry> {
        CORE.iter()
            .chain(self.lanes.iter().flat_map(|lane| lane.iter()))
    }
    /// The entry claiming this argv's program basename and argument key.
    pub fn claim(&self, words: &[String]) -> Option<&Entry> {
        let (program, args) = words.split_first()?;
        let name = basename(program);
        self.entries().find(|entry| {
            entry.heads.contains(&name)
                && (entry.subcommands.is_empty()
                    || entry.subcommands.iter().any(|key| key_matches(key, args)))
        })
    }
    /// Whether any entry claims a form of this program basename.
    pub fn claims_program(&self, program: &str) -> bool {
        let name = basename(program);
        self.entries().any(|entry| entry.heads.contains(&name))
    }
    /// Every (head, key) claimed twice, or claimed beside an entry that
    /// claims all forms of the same head. Empty for a valid registry.
    pub fn conflicts(&self) -> Vec<(&'static str, &'static str)> {
        let entries: Vec<&Entry> = self.entries().collect();
        let mut found = Vec::new();
        for (at, first) in entries.iter().enumerate() {
            for second in &entries[at + 1..] {
                for head in first.heads.iter().filter(|h| second.heads.contains(h)) {
                    if first.subcommands.is_empty() || second.subcommands.is_empty() {
                        found.push((*head, ""));
                    }
                    for key in first.subcommands.iter() {
                        if second.subcommands.contains(key) {
                            found.push((*head, *key));
                        }
                    }
                }
            }
        }
        found
    }
    /// Classify native argv through this registry. Executes nothing.
    pub fn classify_argv(&self, argv: &[OsString]) -> Classification {
        self.analyze_argv(argv, None, &[]).0
    }
    /// As [`Self::classify_argv`], with endpoint facts and project files.
    pub fn analyze_argv(
        &self,
        argv: &[OsString],
        context: Option<(&EndpointContext, u64)>,
        files: &[ProjectFile],
    ) -> (Classification, AnalysisStats) {
        match context {
            Some((context, now)) => {
                crate::locality::analyze_argv_in(self, argv, context, now, files)
            }
            None => crate::argv::analyze_argv_in(self, argv, files),
        }
    }

    /// Whether a lane entry claims `words`; charges nothing.
    fn lane_claims(&self, words: &[String]) -> bool {
        let Some((program, args)) = words.split_first() else {
            return false;
        };
        let name = basename(program);
        self.lanes.iter().flat_map(|lane| lane.iter()).any(|entry| {
            entry.heads.contains(&name)
                && (entry.subcommands.is_empty()
                    || entry.subcommands.iter().any(|key| key_matches(key, args)))
        })
    }
    /// The lane entry claiming `words`, charging every comparison made.
    fn lane_claim(&self, words: &[String], b: &mut Budget) -> Checked<Option<&'a Entry>> {
        let lanes: &'a [&'a [Entry]] = self.lanes;
        let Some((program, args)) = words.split_first() else {
            return Ok(None);
        };
        let name = basename(program);
        for entry in lanes.iter().flat_map(|lane| lane.iter()) {
            if !b.one_of(name, entry.heads)? {
                continue;
            }
            if entry.subcommands.is_empty() {
                return Ok(Some(entry));
            }
            for key in entry.subcommands {
                b.charge(1 + key.len())?;
                if key_matches(key, args) {
                    return Ok(Some(entry));
                }
            }
        }
        Ok(None)
    }
}

/// What a recognizer may read and the core classifier it may call.
pub struct Context<'a> {
    pub(crate) budget: &'a mut Budget,
    pub(crate) registry: &'a Registry<'a>,
    pub(crate) endpoint: Option<&'a EndpointContext>,
    pub(crate) files: &'a [ProjectFile],
    pub(crate) depth: usize,
}

impl Context<'_> {
    /// Charge bounded work before doing it.
    pub fn charge(&mut self, amount: usize) -> Result<(), Reason> {
        self.budget.charge(amount)
    }
    /// A charged byte comparison.
    pub fn eq(&mut self, a: &str, b: &str) -> Result<bool, Reason> {
        self.budget.eq(a, b)
    }
    pub fn one_of(&mut self, a: &str, choices: &[&str]) -> Result<bool, Reason> {
        self.budget.one_of(a, choices)
    }
    /// The counters charged so far.
    pub fn stats(&self) -> AnalysisStats {
        *self.budget
    }
    /// Nesting depth of the invocation being recognized.
    pub fn depth(&self) -> usize {
        self.depth
    }
    /// The captured project file of this kind, when the caller read one.
    pub fn project_file(&self, kind: ProjectFileKind) -> Option<&ProjectFile> {
        self.files.iter().find(|file| file.kind == kind)
    }
    /// Classify one traced leaf invocation through the core classifier,
    /// one nesting level deeper, with the same endpoint facts and files.
    pub fn classify_leaf(&mut self, words: &[String]) -> Result<Classification, Reason> {
        self.budget.depth(self.depth + 1)?;
        self.budget.invocation()?;
        if words.first().is_none_or(String::is_empty) {
            return Ok(Classification::unknown(Reason::EmptyCommand));
        }
        let mut nested = Context {
            budget: &mut *self.budget,
            registry: self.registry,
            endpoint: self.endpoint,
            files: self.files,
            depth: self.depth + 1,
        };
        leaf(words, &mut nested)
    }
    /// Parse one recipe line with the bounded shell grammar and classify
    /// each invocation as a leaf. Unsupported syntax is a refusal.
    pub fn classify_line(&mut self, source: &str) -> Result<Vec<Classification>, Reason> {
        if source.len() > crate::MAX_INPUT_BYTES {
            return Err(Reason::InputLimit);
        }
        let mut commands = Vec::new();
        Parser::new(source).commands(self.depth + 1, self.budget, &mut commands)?;
        let mut leaves = Vec::with_capacity(commands.len());
        for command in commands {
            leaves.push(self.classify_leaf(&command.words)?);
        }
        Ok(leaves)
    }
    /// Combine leaves exactly as a shell compound: one class, COMPOUND_LOCAL
    /// or COMPOUND_REMOTE, COMPOUND_MIXED, or the first UNKNOWN.
    pub fn aggregate(&mut self, leaves: &[Classification]) -> Result<Classification, Reason> {
        crate::aggregate(leaves, self.budget)
    }
}

/// One classified invocation: endpoint-owned programs first when facts are
/// present (as before), then the registry.
pub(crate) fn leaf(words: &[String], cx: &mut Context<'_>) -> Checked<Classification> {
    if let Some(endpoint) = cx.endpoint {
        if let Some(result) = crate::locality::recognize(words, endpoint, cx.budget)? {
            return Ok(result);
        }
        if let Some(result) = crate::locality::local_leaf(words, cx.budget)? {
            return Ok(result);
        }
    }
    dispatch(words, cx)
}

/// The frozen core chain, then a claiming lane entry for what it leaves
/// UNKNOWN or refuses. A core refusal other than a work or size limit (for
/// example the Go grammar's UNRESOLVED_COMMAND for `go install`) is a
/// replaceable core UNKNOWN; a limit refusal stands. A lane cannot replace
/// a core family's UNKNOWN or refusal with another UNKNOWN or a refusal;
/// for any other head the claiming lane decides. Unclaimed input keeps the
/// core answer exactly.
fn dispatch(words: &[String], cx: &mut Context<'_>) -> Checked<Classification> {
    let registry = cx.registry;
    let core = match core_chain(words, cx.budget) {
        Ok(core) if core.classification != JobClass::Unknown => return Ok(core),
        // A refusal no lane claims stands unchanged, with no extra charge.
        Err(reason) if is_limit(reason) || !registry.lane_claims(words) => return Err(reason),
        other => other,
    };
    let Some(entry) = registry.lane_claim(words, cx.budget)? else {
        return core;
    };
    let owned = CORE
        .iter()
        .any(|core| core.heads.contains(&basename(&words[0])));
    match (entry.recognize)(words, cx) {
        Ok(result) if !owned || result.classification != JobClass::Unknown => Ok(result),
        Err(reason) if !owned => Err(reason),
        _ => core,
    }
}

/// Work and size refusals, which no lane may override.
fn is_limit(reason: Reason) -> bool {
    matches!(
        reason,
        Reason::WorkLimit
            | Reason::TokenLimit
            | Reason::InvocationLimit
            | Reason::NestingLimit
            | Reason::InputLimit
    )
}

/// Exactly the pre-registry native argv order: Go/SwiftPM/CMake, Python,
/// `bun test`, then the protocol-1 rules.
fn core_chain(words: &[String], b: &mut Budget) -> Checked<Classification> {
    if let Some(classification) = crate::native::recognize(words, b)? {
        return Ok(classification);
    }
    if let Some(classification) = crate::python::recognize(words, b)? {
        return Ok(classification);
    }
    if Budget::eq(b, &words[0], "bun")?
        && match words.get(1) {
            Some(word) => Budget::eq(b, word, "test")?,
            None => false,
        }
    {
        crate::rules::recognize_bun_test(&words[2..], b)
    } else {
        crate::rules::recognize(words, b)
    }
}

/// Public constructors for recognizers outside this crate's core.
impl Classification {
    /// A recognized local record of a consistent (class, reason) pair.
    pub fn recognized(classification: JobClass, reason: Reason) -> Self {
        Self::new(classification, reason)
    }
    /// An UNKNOWN/OBSERVE record with `reason`.
    pub fn unresolved(reason: Reason) -> Self {
        Self::unknown(reason)
    }
}
