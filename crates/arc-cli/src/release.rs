//! `arcctl release manifest|verify` (Phase 5, NFR-024; contract
//! `.arc-verify/phase-5-install-release/contract.md`). Lane B owns this
//! module and `release/**` in wave 2.
//!
//! `release manifest <dir> --out <file>` writes the checksum manifest of a
//! release directory: binaries, desktop bundle files and adapter packages,
//! each with SHA-256, size, version and protocol major. `release verify
//! <dir> --manifest <file> [--trusted-key <file>]` runs
//! [`verify_api::verify_release`], names the offending file and exits
//! non-zero on any refusal, including an adapter entry whose permission
//! disclosure is missing or differs from this arcctl's ([`disclosure`]).
//! Both reuse the VND-016 helpers
//! (`crate::plugins::release_seam`); no new crypto or manifest dependency.
//!
//! Release files are laid out as `bin/` (binaries), `desktop/` (desktop
//! bundle files), `adapters/<vendor>/` (`arcctl plugins package` output)
//! and the root documents LICENSE, CHANGELOG.md, SBOM.json, INSTALL.md and
//! COMPATIBILITY.md; see `docs/install.md`.
use clap::Subcommand;
use std::{path::PathBuf, process::ExitCode};

mod disclosure;
mod manifest;
mod model;
mod sbom;
mod scan;
pub(crate) mod verify_api;

#[derive(Debug, Subcommand)]
pub(crate) enum ReleaseCommand {
    /// Write the checksum manifest of a release directory
    Manifest {
        /// The release directory
        dir: PathBuf,
        /// Where to write the manifest
        #[arg(long, value_name = "FILE")]
        out: PathBuf,
        /// The source workspace whose Cargo.toml, package.json files,
        /// Cargo.lock and bun.lock state the version and the SBOM
        #[arg(long, value_name = "DIR", default_value = ".")]
        source: PathBuf,
    },
    /// Verify a release directory against its manifest before installing
    Verify {
        /// The release directory
        dir: PathBuf,
        /// The release manifest
        #[arg(long, value_name = "FILE")]
        manifest: PathBuf,
        /// A pinned trusted-key file; the detached signature
        /// `<manifest>.sig` must verify against it
        #[arg(long, value_name = "FILE")]
        trusted_key: Option<PathBuf>,
    },
}

fn refused(code: &str, refusal: &verify_api::ReleaseRefusal) -> ExitCode {
    eprintln!(
        "{code} ({reason}): {path}\n{detail}",
        reason = refusal.reason.as_str(),
        path = refusal.path,
        detail = refusal.detail
    );
    ExitCode::FAILURE
}

pub(crate) fn run(command: ReleaseCommand) -> ExitCode {
    match command {
        ReleaseCommand::Manifest { dir, out, source } => {
            match manifest::write(&dir, &out, &source) {
                Ok(written) => {
                    println!(
                        "Wrote the ARC {} release manifest (protocol {}) to {}: {} files, {} adapter packages, SBOM.json from Cargo.lock and bun.lock.\nSign {} as {} with your release key, then check it with arcctl release verify {} --manifest {} --trusted-key <keys.json>.",
                        written.version,
                        written.protocol_major,
                        out.display(),
                        written.files.len(),
                        written.adapters.len(),
                        out.display(),
                        manifest::signature_path(&out).display(),
                        dir.display(),
                        out.display()
                    );
                    ExitCode::SUCCESS
                }
                Err(refusal) => refused("RELEASE_MANIFEST_REFUSED", &refusal),
            }
        }
        ReleaseCommand::Verify {
            dir,
            manifest,
            trusted_key,
        } => match verify_api::verify_release(&dir, &manifest, trusted_key.as_deref()) {
            Ok(verified) => {
                let signed = verified.key_id.map_or_else(
                    || {
                        "unsigned check: pass --trusted-key to require the detached signature"
                            .to_owned()
                    },
                    |key| format!("signed by the pinned key {key}"),
                );
                println!(
                    "Verified the ARC {} release (protocol {}): {} files match {} ({signed}).",
                    verified.version,
                    verified.protocol_major,
                    verified.files,
                    manifest.display()
                );
                ExitCode::SUCCESS
            }
            Err(refusal) => {
                let code = refused("RELEASE_VERIFY_REFUSED", &refusal);
                eprintln!("Nothing was installed.");
                code
            }
        },
    }
}
