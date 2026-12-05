//! SRS 11.2 learning-path isolation (POL-002 item 5, DEC-014 item 3,
//! ADR-010 item 2): learning is Rust plus SQLite aggregates on this host.
//! No LLM, GPU, Python ML service or network runtime is linked into the
//! crates that learn (`arc-policy`, `arc-storage`), and no learning module
//! opens a network connection, spawns a process or calls a model.
//!
//! Deterministic and offline: the tests read only this repository's
//! `Cargo.toml` files, `Cargo.lock` and learning sources, located through
//! `CARGO_MANIFEST_DIR`. No network, account configuration or cargo
//! subprocess is used. Each check is a function whose failure is also
//! proven here on a mutated copy of the real input, so neither assertion
//! can pass vacuously.
use std::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    fs,
    path::{Path, PathBuf},
};

/// Network, TLS, async-network, HTTP, ML-runtime and Python-binding crates
/// (async runtimes and sockets; HTTP/WebSocket; TLS; ML runtimes, LLM
/// clients and GPU bindings; Python bindings).
const DENIED_CRATES: &str = "tokio mio socket2 async-std async-io smol polling \
    hyper hyper-util h2 h3 http httparse reqwest ureq curl curl-sys isahc attohttpc surf \
    tungstenite tokio-tungstenite quinn \
    rustls tokio-rustls rustls-webpki webpki native-tls tokio-native-tls openssl \
    openssl-sys ring aws-lc-rs aws-lc-sys schannel \
    tch torch-sys ort ort-sys candle-core candle-nn tract-onnx tract-core onnxruntime burn \
    tensorflow llama-cpp-2 llm async-openai openai ollama-rs cudarc wgpu \
    pyo3 pyo3-ffi cpython python3-sys numpy";

/// Source tokens of network, process-spawn, model or URL use (case-sensitive:
/// `Python` is a detector tool family; a lowercase `python` is a binding,
/// crate or interpreter name).
const DENIED_TOKENS: &str = "std::net tokio::net os::unix::net TcpStream TcpListener \
    UdpSocket UnixStream UnixListener libc::socket libc::connect reqwest hyper rustls \
    std::process Command::new python pyo3 onnx candle http:// https://";

/// The entries of a whitespace-separated list.
fn denied(list: &str) -> impl Iterator<Item = &str> {
    list.split_whitespace()
}

/// The learning path (contract.md, Phase 4): files and directories.
const LEARNING_PATHS: &str = "crates/arc-policy/src/learning.rs \
    crates/arc-policy/src/learning crates/arc-storage/src/learning.rs \
    crates/arc-storage/src/learning crates/arc-storage/src/learning_stats.rs \
    crates/arc-storage/src/learning_stats crates/arc-storage/src/adaptive_windows.rs \
    crates/arc-storage/src/adaptive_windows crates/arc-storage/src/policy/learned.rs \
    crates/arc-daemon/src/learning_dispatch.rs crates/arc-daemon/src/db_worker/learning_tuning.rs";

/// The typed reads are answered on the daemon's authenticated, host-local
/// Unix-domain IPC stream that `policy_dispatch` hands to this file, which
/// never connects, binds or listens: only these exact lines may name it.
const DISPATCH: &str = "crates/arc-daemon/src/learning_dispatch.rs";
const IPC_STREAM_LINES: [&str; 2] = ["use tokio::net::UnixStream;", "stream: &UnixStream,"];

fn workspace_root() -> PathBuf {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let manifest = fs::read_to_string(root.join("Cargo.toml")).unwrap();
    assert!(manifest.contains("[workspace]"), "{}", root.display());
    root
}

fn read(path: &Path) -> String {
    fs::read_to_string(path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()))
}

#[derive(Default)]
struct LockPackage {
    name: String,
    version: String,
    /// `None` for a workspace member.
    source: Option<String>,
    dependencies: Vec<String>,
}

fn unquote(value: &str) -> String {
    let value = value.trim().trim_end_matches(',');
    value.trim().trim_matches('"').to_owned()
}

fn parse_lock(text: &str) -> Vec<LockPackage> {
    let mut packages: Vec<LockPackage> = Vec::new();
    let mut in_dependencies = false;
    for line in text.lines().map(str::trim) {
        if line == "[[package]]" {
            packages.push(LockPackage::default());
            in_dependencies = false;
            continue;
        }
        let Some(package) = packages.last_mut() else {
            continue;
        };
        if in_dependencies {
            if line.starts_with(']') {
                in_dependencies = false;
            } else if !line.is_empty() {
                package.dependencies.push(unquote(line));
            }
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        match key.trim() {
            "name" => package.name = unquote(value),
            "version" => package.version = unquote(value),
            "source" => package.source = Some(unquote(value)),
            // Cargo writes every dependency list one entry per line.
            "dependencies" => in_dependencies = value.trim() == "[",
            _ => {}
        }
    }
    assert!(!packages.is_empty(), "Cargo.lock lists no package");
    packages
}

/// Lock indices a dependency entry (`name`, `name version` or
/// `name version (source)`) refers to; every version when unversioned.
fn lock_matches(lock: &[LockPackage], entry: &str) -> Vec<usize> {
    let mut parts = entry.split_whitespace();
    let name = parts.next().unwrap_or_default();
    let version = parts.next();
    let found: Vec<usize> = (0..lock.len())
        .filter(|&i| lock[i].name == name && version.is_none_or(|v| lock[i].version == v))
        .collect();
    assert!(!found.is_empty(), "Cargo.lock has no package for `{entry}`");
    found
}

#[derive(Debug, Clone, Default)]
struct Dep {
    key: String,
    workspace: bool,
    package: Option<String>,
    path: Option<String>,
}

/// Split an inline table body on top-level commas.
fn split_top(body: &str) -> Vec<String> {
    let (mut parts, mut current, mut depth, mut quoted) = (Vec::new(), String::new(), 0, false);
    for c in body.chars() {
        match c {
            '"' => quoted = !quoted,
            '[' | '{' if !quoted => depth += 1,
            ']' | '}' if !quoted => depth -= 1,
            ',' if !quoted && depth == 0 => {
                parts.push(std::mem::take(&mut current));
                continue;
            }
            _ => {}
        }
        current.push(c);
    }
    parts.push(current);
    parts
}

fn apply(dep: &mut Dep, attribute: &str, value: &str) {
    let value = value.trim();
    match attribute.trim() {
        "workspace" => dep.workspace = value == "true",
        "package" => dep.package = Some(unquote(value)),
        "path" => dep.path = Some(unquote(value)),
        _ => {}
    }
}

/// The section kind of a manifest header: the normal (non-dev) dependency
/// tables of a crate (`dependencies`, `build-dependencies`, also under
/// `target.<cfg>.`) or the root `workspace.dependencies`, with the key of a
/// dotted single-dependency table.
fn section(header: &str, workspace: bool) -> Option<Option<String>> {
    let mut rest = header;
    if let Some(after) = rest.strip_prefix("target.") {
        let quote = after.chars().next()?;
        let close = after[1..].find(quote)? + 2;
        rest = after[close..].strip_prefix('.')?;
    }
    let tables: &[&str] = if workspace {
        &["workspace.dependencies"]
    } else {
        &["dependencies", "build-dependencies"]
    };
    for table in tables {
        if rest == *table {
            return Some(None);
        }
        if let Some(key) = rest.strip_prefix(table).and_then(|r| r.strip_prefix('.')) {
            return Some(Some(key.trim_matches('"').to_owned()));
        }
    }
    None
}

/// Normal (non-dev) dependencies of a crate manifest, or the root
/// `[workspace.dependencies]` when `workspace` is set.
fn manifest_deps(text: &str, workspace: bool) -> Vec<Dep> {
    let mut deps: Vec<Dep> = Vec::new();
    let mut mode: Option<Option<String>> = None;
    for line in text.lines().map(str::trim) {
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if line.starts_with('[') {
            mode = section(line.trim_matches(|c| c == '[' || c == ']'), workspace);
            if let Some(Some(key)) = &mode {
                deps.push(Dep {
                    key: key.clone(),
                    ..Dep::default()
                });
            }
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        match &mode {
            None => {}
            Some(Some(_)) => apply(deps.last_mut().unwrap(), key, value),
            Some(None) => {
                let key = key.trim().trim_matches('"');
                let (name, attribute) = key.split_once('.').unwrap_or((key, ""));
                let mut dep = Dep {
                    key: name.to_owned(),
                    ..Dep::default()
                };
                apply(&mut dep, attribute, value);
                let value = value.trim();
                if let Some(body) = value.strip_prefix('{').and_then(|v| v.strip_suffix('}')) {
                    for part in split_top(body) {
                        if let Some((k, v)) = part.split_once('=') {
                            apply(&mut dep, k, v);
                        }
                    }
                }
                deps.push(dep);
            }
        }
    }
    deps
}

fn package_name(manifest: &str) -> String {
    let mut in_package = false;
    for line in manifest.lines().map(str::trim) {
        if line.starts_with('[') {
            in_package = line == "[package]";
        } else if in_package {
            if let Some(("name", value)) = line.split_once('=').map(|(k, v)| (k.trim(), v)) {
                return unquote(value);
            }
        }
    }
    panic!("manifest without [package] name");
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
enum Node {
    Member(PathBuf),
    External(usize),
}

/// Walk the normal dependency closure of `roots` (crate directories under
/// the workspace root). Returns every reached crate name and, for each
/// denied crate, `name: path`.
fn closure(root: &Path, lock_text: &str, roots: &[&str]) -> (BTreeSet<String>, Vec<String>) {
    let lock = parse_lock(lock_text);
    let shared: BTreeMap<String, Dep> = manifest_deps(&read(&root.join("Cargo.toml")), true)
        .into_iter()
        .map(|dep| (dep.key.clone(), dep))
        .collect();
    let label = |node: &Node| match node {
        Node::Member(dir) => package_name(&read(&dir.join("Cargo.toml"))),
        Node::External(i) => format!("{} {}", lock[*i].name, lock[*i].version),
    };
    let mut parent: BTreeMap<Node, Option<Node>> = BTreeMap::new();
    let mut queue: VecDeque<Node> = VecDeque::new();
    for dir in roots {
        let node = Node::Member(root.join(dir).canonicalize().unwrap());
        parent.insert(node.clone(), None);
        queue.push_back(node);
    }
    while let Some(node) = queue.pop_front() {
        let children: Vec<Node> = match &node {
            Node::External(i) => lock[*i]
                .dependencies
                .iter()
                .flat_map(|entry| lock_matches(&lock, entry))
                .map(Node::External)
                .collect(),
            Node::Member(dir) => {
                let manifest = read(&dir.join("Cargo.toml"));
                let member = package_name(&manifest);
                let entry = lock
                    .iter()
                    .find(|p| p.name == member && p.source.is_none())
                    .unwrap_or_else(|| panic!("Cargo.lock has no member `{member}`"));
                let mut out = Vec::new();
                for mut dep in manifest_deps(&manifest, false) {
                    let base = if dep.workspace {
                        let shared = shared.get(&dep.key).unwrap_or_else(|| {
                            panic!("`{}` of {member} is not a workspace dependency", dep.key)
                        });
                        dep.package = dep.package.or(shared.package.clone());
                        dep.path = shared.path.clone();
                        root.to_path_buf()
                    } else {
                        dir.clone()
                    };
                    if let Some(path) = &dep.path {
                        out.push(Node::Member(base.join(path).canonicalize().unwrap()));
                        continue;
                    }
                    let name = dep.package.unwrap_or(dep.key);
                    let resolved: Vec<usize> = entry
                        .dependencies
                        .iter()
                        .filter(|e| e.split_whitespace().next() == Some(name.as_str()))
                        .flat_map(|e| lock_matches(&lock, e))
                        .collect();
                    assert!(!resolved.is_empty(), "lock of {member} lists no `{name}`");
                    out.extend(resolved.into_iter().map(Node::External));
                }
                out
            }
        };
        for child in children {
            if !parent.contains_key(&child) {
                parent.insert(child.clone(), Some(node.clone()));
                queue.push_back(child);
            }
        }
    }
    let mut names = BTreeSet::new();
    let mut offenders = Vec::new();
    for node in parent.keys() {
        let name = match node {
            Node::Member(_) => label(node),
            Node::External(i) => lock[*i].name.clone(),
        };
        if denied(DENIED_CRATES).any(|crate_name| crate_name == name) {
            let mut chain = vec![label(node)];
            let mut at = parent[node].clone();
            while let Some(step) = at {
                chain.push(label(&step));
                at = parent[&step].clone();
            }
            chain.reverse();
            offenders.push(format!("{name}: {}", chain.join(" -> ")));
        }
        names.insert(name);
    }
    (names, offenders)
}

const LEARNING_CRATES: &[&str] = &["crates/arc-policy", "crates/arc-storage"];

#[test]
fn learning_dependency_closure_has_no_network_tls_or_ml_runtime() {
    let root = workspace_root();
    let (names, offenders) = closure(&root, &read(&root.join("Cargo.lock")), LEARNING_CRATES);
    for expected in [
        "arc-policy",
        "arc-storage",
        "arc-core",
        "rusqlite",
        "serde_json",
    ] {
        assert!(
            names.contains(expected),
            "closure misses {expected}: {names:?}"
        );
    }
    assert!(
        offenders.is_empty(),
        "denied crates in the learning closure:\n{}",
        offenders.join("\n")
    );
}

/// The closure check names an offender and the path that reached it: the
/// real lock with `tokio` added under `rusqlite` must fail.
#[test]
fn dependency_check_names_an_injected_offender_and_its_path() {
    let root = workspace_root();
    let lock = read(&root.join("Cargo.lock"));
    let at = lock.find("[[package]]\nname = \"rusqlite\"\n").unwrap();
    let list = at + lock[at..].find("dependencies = [\n").unwrap() + "dependencies = [\n".len();
    let mutated = format!("{} \"tokio\",\n{}", &lock[..list], &lock[list..]);
    let (_, offenders) = closure(&root, &mutated, LEARNING_CRATES);
    assert!(
        offenders.iter().any(|o| o.starts_with("tokio: arc-")
            && o.contains(" -> rusqlite ")
            && o.contains(" -> tokio ")),
        "{offenders:?}"
    );
}

fn rust_files(path: &Path, out: &mut Vec<PathBuf>) {
    if path.is_dir() {
        let mut entries: Vec<PathBuf> = fs::read_dir(path)
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .collect();
        entries.sort();
        let before = out.len();
        for entry in entries {
            rust_files(&entry, out);
        }
        assert!(
            out.len() > before,
            "no Rust source under {}",
            path.display()
        );
    } else if path.extension().is_some_and(|e| e == "rs") {
        out.push(path.to_path_buf());
    }
}

/// Denied tokens of one source file, `path:line: token`.
fn scan(relative: &str, text: &str) -> Vec<String> {
    let mut found = Vec::new();
    for (number, line) in text.lines().enumerate() {
        let trimmed = line.trim();
        if relative == DISPATCH && IPC_STREAM_LINES.contains(&trimmed) {
            continue;
        }
        for token in denied(DENIED_TOKENS).filter(|t| line.contains(t)) {
            found.push(format!("{relative}:{}: {token}: {trimmed}", number + 1));
        }
    }
    found
}

fn learning_sources(root: &Path) -> Vec<(String, String)> {
    let mut files = Vec::new();
    for listed in denied(LEARNING_PATHS) {
        let path = root.join(listed);
        assert!(path.exists(), "learning path {listed} does not exist");
        rust_files(&path, &mut files);
    }
    files.sort();
    files.dedup();
    files
        .into_iter()
        .map(|file| {
            let relative = file
                .strip_prefix(root)
                .unwrap()
                .to_string_lossy()
                .into_owned();
            let text = read(&file);
            (relative, text)
        })
        .collect()
}

#[test]
fn learning_modules_use_no_network_process_or_model_calls() {
    let root = workspace_root();
    let sources = learning_sources(&root);
    let listed = denied(LEARNING_PATHS).count();
    assert!(listed == 11 && sources.len() >= listed, "{sources:?}");
    let found: Vec<String> = sources
        .iter()
        .flat_map(|(relative, text)| scan(relative, text))
        .collect();
    assert!(
        found.is_empty(),
        "network, process or model use on the learning path:\n{}",
        found.join("\n")
    );
}

/// The source check flags an inserted network import, and the narrow
/// IPC-stream allowance covers only its exact lines.
#[test]
fn source_check_flags_an_inserted_network_call() {
    let root = workspace_root();
    let sources = learning_sources(&root);
    let (relative, text) = sources
        .iter()
        .find(|(r, _)| r == "crates/arc-policy/src/learning/adaptive.rs")
        .unwrap();
    let mutated = format!("use std::net::TcpStream;\n{text}");
    let found = scan(relative, &mutated);
    assert!(
        found.iter().any(|f| f.contains(":1: std::net:"))
            && found.iter().any(|f| f.contains(":1: TcpStream:")),
        "{found:?}"
    );
    let allowed = IPC_STREAM_LINES.join("\n");
    assert!(scan(DISPATCH, &allowed).is_empty());
    let connect = scan(DISPATCH, "let s = UnixStream::connect(path);\n");
    assert!(
        connect.iter().any(|f| f.contains("UnixStream")),
        "{connect:?}"
    );
}
