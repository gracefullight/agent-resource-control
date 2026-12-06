//! `arcctl plugins package <vendor> --out <dir>` and, since cycle
//! `phase-2-packages-sdk`, `plugins install|uninstall|update <vendor>`
//! (VND-003, VND-016; contract `.arc-verify/phase-2-packages-sdk/contract.md`).
//!
//! Every vendor goes through the package-generator [`registry`]. The Codex
//! public package is unchanged: no local hook management (AT-PLG-02,
//! ADR-013, R-002); local hooks stay the separate `arcctl hooks install`.
//! A vendor without a registered format is refused before anything is
//! written. `--out` must be absent, empty, or a package this command wrote
//! earlier (only generated paths, and the format's own earlier-package
//! marker); anything else is refused with zero bytes written. Install and
//! uninstall run the shared [`install_core`]; update is Lane C's
//! [`signed`]. Since Phase 5, install and uninstall of the four hook-only
//! vendors take [`hook_route`], the existing `arcctl hooks install|uninstall`
//! route; `package` and `update` still refuse them. Nothing is published or
//! submitted.
use arc_ipc::plugins::VendorId;
use std::{
    collections::BTreeSet,
    fs, io,
    path::{Path, PathBuf},
    process::ExitCode,
};

mod antigravity;
mod claude_code;
mod codex;
mod codex_install;
mod deepseek_harness;
mod hook_route;
pub(crate) mod install_core;
mod opencode;
mod pi;
mod qwen_code;
pub(crate) mod registry;
// Seam (wave 1): Lane C implements and calls the rest of this interface.
#[allow(dead_code)]
mod signed;
#[allow(unused_imports)] // Phase 5 seam: release verification (Lane B).
pub(crate) use signed::release_seam;

use crate::hooks::Scope;
use registry::{PackageFile, PackageFormat};
pub(super) use signed::UpdateRequest;

/// The registered format, or the hook-only refusal printed.
fn registered(vendor: VendorId) -> Result<&'static dyn PackageFormat, ExitCode> {
    registry::format(vendor).ok_or_else(|| {
        eprintln!("{}", registry::unregistered(vendor));
        ExitCode::FAILURE
    })
}

fn exit(result: Result<(), String>) -> ExitCode {
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("{message}");
            ExitCode::FAILURE
        }
    }
}

pub(super) fn run(vendor: VendorId, out: &Path, with_manifest: bool) -> ExitCode {
    let format = match registered(vendor) {
        Ok(format) => format,
        Err(code) => return code,
    };
    let files = match format.files() {
        Ok(files) => files,
        Err(error) => return exit(Err(error.to_string())),
    };
    let manifest = match with_manifest.then(|| signed::manifest(vendor, &files)) {
        None => None,
        Some(Ok(manifest)) => Some(manifest),
        Some(Err(error)) => return exit(Err(error.to_string())),
    };
    if let Err(message) = check_out(format, out, &files) {
        eprintln!("PLUGINS_PACKAGE_REFUSED\n{message} Nothing was written.");
        return ExitCode::FAILURE;
    }
    let manifest = manifest.map(|manifest| {
        let mut bytes = serde_json::to_vec_pretty(&manifest).expect("manifest");
        bytes.push(b'\n');
        (signed::manifest_path(out), bytes)
    });
    let written = write(out, &files).and_then(|()| match &manifest {
        Some((path, bytes)) => fs::write(path, bytes),
        None => Ok(()),
    });
    if let Err(error) = written {
        eprintln!(
            "PLUGINS_PACKAGE_WRITE_FAILED\nCannot write the package under {}: {error}. Check the directory's permissions and retry.",
            out.display()
        );
        return ExitCode::FAILURE;
    }
    print!("{}", format.written(out, &files));
    if let Some((path, _)) = &manifest {
        println!("Checksum manifest: {}", path.display());
    }
    ExitCode::SUCCESS
}

pub(super) fn install(
    vendor: VendorId,
    scope: Scope,
    workspace: Option<&Path>,
    package: Option<&Path>,
    dry_run: bool,
) -> ExitCode {
    if hook_route::is_hook_only(vendor) {
        return hook_route::install(vendor, scope, workspace, package, dry_run);
    }
    match registered(vendor) {
        Ok(format) => exit(install_core::install_format(
            format, scope, workspace, package, dry_run,
        )),
        Err(code) => code,
    }
}

pub(super) fn uninstall(
    vendor: VendorId,
    scope: Scope,
    workspace: Option<&Path>,
    dry_run: bool,
) -> ExitCode {
    if hook_route::is_hook_only(vendor) {
        return hook_route::uninstall(vendor, scope, workspace, dry_run);
    }
    match registered(vendor) {
        Ok(format) => exit(install_core::uninstall_format(
            format, scope, workspace, dry_run,
        )),
        Err(code) => code,
    }
}

pub(super) fn update(request: &UpdateRequest<'_>) -> ExitCode {
    match registered(request.vendor) {
        Ok(_) => signed::update(request),
        Err(code) => code,
    }
}

/// The output directory must be absent, empty, or an earlier ARC package.
fn check_out(format: &dyn PackageFormat, out: &Path, files: &[PackageFile]) -> Result<(), String> {
    let shown = out.display();
    let metadata = match fs::symlink_metadata(out) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(format!("Cannot inspect --out {shown}: {error}.")),
    };
    if !metadata.is_dir() {
        return Err(format!(
            "--out {shown} is not a directory; pass a new or empty directory."
        ));
    }
    let allowed = generated_paths(files);
    let mut found = Vec::new();
    walk(out, Path::new(""), &mut found)
        .map_err(|error| format!("Cannot read --out {shown}: {error}."))?;
    if found.is_empty() {
        return Ok(());
    }
    // A symlinked entry could redirect a write outside --out.
    let foreign = found
        .iter()
        .find(|(path, symlink)| *symlink || !allowed.contains(path))
        .map(|(path, _)| path);
    let ours = foreign.is_none() && format.is_earlier_package(out);
    if ours {
        return Ok(());
    }
    let example = foreign.map_or("plugin.json".to_owned(), |path| path.display().to_string());
    Err(format!(
        "--out {shown} is not empty and was not written by arcctl plugins package (found {example}); pass a new or empty directory."
    ))
}

/// Every generated file and its parent directories, relative to the root.
fn generated_paths(files: &[PackageFile]) -> BTreeSet<PathBuf> {
    let mut paths = BTreeSet::new();
    for (path, _) in files {
        let mut path = PathBuf::from(path);
        loop {
            paths.insert(path.clone());
            if !path.pop() || path.as_os_str().is_empty() {
                break;
            }
        }
    }
    paths
}

/// Every entry below `root` as (relative path, is a symlink); symlinks are
/// not followed.
fn walk(root: &Path, relative: &Path, found: &mut Vec<(PathBuf, bool)>) -> io::Result<()> {
    for entry in fs::read_dir(root.join(relative))? {
        let entry = entry?;
        let path = relative.join(entry.file_name());
        let kind = entry.file_type()?;
        found.push((path.clone(), kind.is_symlink()));
        if kind.is_dir() {
            walk(root, &path, found)?;
        }
    }
    Ok(())
}

fn write(out: &Path, files: &[PackageFile]) -> io::Result<()> {
    for (path, bytes) in files {
        let target = out.join(path);
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(&target, bytes)?;
    }
    Ok(())
}
