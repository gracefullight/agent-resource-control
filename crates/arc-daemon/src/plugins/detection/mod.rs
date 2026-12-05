//! Lane A: offline, bounded detection of the eleven vendors (VND-001; SRS
//! §5.5 step 1). Reads only documented install locations and manifests under
//! the context's HOME, PATH and project root, and runs at most a documented
//! version query on the explicit PATH within `version_query_timeout`. Never
//! writes vendor configuration. Returns at most one entry per scope, in
//! global, user, project order, for the scopes the vendor documents.
//!
//! The rule, from the cited fact table in `docs/requirements/closing.md`:
//! - **global** is present when an executable resolves on the explicit PATH
//!   outside HOME, or a documented global file exists under the system root;
//! - **user** is present when an executable resolves under HOME (or outside
//!   HOME for a vendor that documents no global scope), or a documented user
//!   file exists under HOME;
//! - **project** is examined only for a request with a project root, and is
//!   present when a documented project file exists under it.
//!
//! A present scope is `installed` with version V and the location that made
//! it present. V comes from that scope's executable, else from the user
//! executable, else from the one outside HOME. Without any executable, or
//! when V cannot be obtained, the scope is `unavailable` with its reason; a
//! timed-out query is never "not installed". A documented file that exists
//! but cannot be read or parsed makes its scope `unreadable_manifest`.
use super::Context;
use arc_ipc::plugins::{Detection, Scope, UnavailableReason, VendorId};
use std::path::{Path, PathBuf};

mod locate;
#[cfg(test)]
mod tests;
mod vendors;
mod version;

use locate::{Files, Located};
use vendors::{Spec, VersionSource};

/// Documented global locations are resolved under `context.system_root`
/// (`ARC_PLUGINS_SYSTEM_ROOT`, see [`super::SYSTEM_ROOT`]).
pub(crate) fn detect(vendor: VendorId, context: &Context) -> Vec<Detection> {
    detect_in(vendors::spec(vendor), context, &context.system_root)
}

fn detect_in(spec: Spec, context: &Context, system_root: &Path) -> Vec<Detection> {
    let home = context.home.as_deref();
    let found = locate::executables(spec.executables, context.path.as_deref(), home);
    let (global_exe, user_exe) = match spec.global {
        Some(_) => (found.outside, found.user),
        None => (None, found.user.or(found.outside)),
    };
    let mut versions = Versions::default();
    let mut at = |scope, exe: Option<&Located>, files: Files| {
        let fallback = exe.or(user_exe.as_ref()).or(global_exe.as_ref());
        resolve(scope, exe, files, fallback, |exe| {
            versions.of(exe, spec.version, context)
        })
    };
    let mut detections = Vec::with_capacity(3);
    if let Some(entries) = spec.global {
        let files = locate::files(system_root, entries);
        detections.push(at(Scope::Global, global_exe.as_ref(), files));
    }
    let user_files = home.map_or(Files::Absent, |home| locate::files(home, spec.user));
    detections.push(at(Scope::User, user_exe.as_ref(), user_files));
    if let Some(entries) = spec.project {
        detections.push(match context.project_root() {
            Some(root) => at(Scope::Project, None, locate::files(root, entries)),
            None => Detection::Unavailable {
                scope: Scope::Project,
                reason: UnavailableReason::ProjectScopeNotRequested,
            },
        });
    }
    detections
}

fn resolve(
    scope: Scope,
    exe: Option<&Located>,
    files: Files,
    fallback: Option<&Located>,
    mut version: impl FnMut(&Located) -> Result<String, UnavailableReason>,
) -> Detection {
    let location = match (files, exe) {
        (Files::Unreadable, _) => {
            return Detection::Unavailable {
                scope,
                reason: UnavailableReason::UnreadableManifest,
            }
        }
        (_, Some(exe)) => exe.text.clone(),
        (Files::Present(file), None) => file.text,
        (Files::Absent, None) => return Detection::NotInstalled { scope },
    };
    let outcome = fallback.map_or(Err(UnavailableReason::VersionQueryFailed), &mut version);
    match outcome {
        Ok(version) => Detection::Installed {
            scope,
            version,
            location,
        },
        Err(reason) => Detection::Unavailable { scope, reason },
    }
}

/// One version per executable and detection, so no query runs twice.
#[derive(Default)]
struct Versions(Vec<(PathBuf, Result<String, UnavailableReason>)>);

impl Versions {
    fn of(
        &mut self,
        exe: &Located,
        source: VersionSource,
        context: &Context,
    ) -> Result<String, UnavailableReason> {
        if let Some((_, known)) = self.0.iter().find(|(path, _)| *path == exe.path) {
            return known.clone();
        }
        let outcome = match source {
            VersionSource::Query(args) => version::query(&exe.path, args, context),
            VersionSource::NpmManifest(package) => locate::npm_version(&exe.path, package),
        };
        self.0.push((exe.path.clone(), outcome.clone()));
        outcome
    }
}

/// Every documented entry of one vendor, for the fixture-free unit checks.
#[cfg(test)]
fn entries(spec: &Spec) -> impl Iterator<Item = &'static vendors::Entry> {
    spec.global
        .into_iter()
        .chain(Some(spec.user))
        .chain(spec.project)
        .flatten()
}
