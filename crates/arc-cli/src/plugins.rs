//! `arcctl plugins list [--json]` (VND-001, VND-004, AT-PLG-04; DEC-003),
//! `plugins enable|disable <vendor>` ([`switch`], Lane A) and
//! `plugins health` ([`health`], Lane C) and `plugins package <vendor>`
//! ([`package`]). Cycle `phase-2-packages-sdk` adds `plugins install`,
//! `uninstall` and `update` (the package registry and shared install core
//! under [`package`]) and the vendor-less SDK entry point
//! `plugins envelope` ([`envelope`]); see
//! `.arc-verify/phase-2-packages-sdk/contract.md`.
//!
//! Reads the daemon's `plugins.catalogue.v1.list` record, the same record the
//! desktop bridge reads. The working directory is sent as the project root so
//! project-scope installs are detected. `--json` prints the validated daemon
//! record verbatim; human output goes through [`render`]. Never changes
//! vendor configuration.
use crate::hooks::Scope;
use arc_ipc::{
    plugins::{self as wire, VendorId},
    Request, PROTOCOL_VERSION, STATUS_OK,
};
use clap::Subcommand;
use std::{
    os::unix::net::UnixStream,
    path::{Path, PathBuf},
    process::ExitCode,
    time::Duration,
};

mod envelope;
mod health;
mod override_scan;
mod package;
mod render;
mod switch;

/// NFR-024 item 10: the release manifest reads each adapter's permission
/// disclosure from the same registered format its install notice prints.
pub(crate) use package::registry::{format as package_format, PackageFormat};
#[allow(unused_imports)] // Phase 5 seam: release verification (Lane B).
pub(crate) use package::release_seam;

/// Every vendor `arcctl plugins uninstall <vendor> --scope user` serves, in
/// catalogue order: the seven package vendors and, since Phase 5, the four
/// hook-only vendors through their hook route. An absent install prints a
/// line starting `No ARC package for ` and succeeds.
pub(crate) const fn user_scope_vendors() -> [VendorId; 11] {
    VendorId::ALL
}

/// Phase 5 seam (contract, frozen; `arcctl setup`, Lane A): the existing
/// transactional `arcctl plugins install <vendor> --scope user` route, with
/// its permission notice, journal and rollback, for one vendor the user
/// selected. No other install path exists. A hook-only vendor takes its
/// `arcctl hooks install` route (`package::hook_route`).
#[allow(dead_code)] // Called by Lane A's `arcctl setup install`.
pub(crate) fn install_user_scope(vendor: VendorId, dry_run: bool) -> ExitCode {
    package::install(vendor, Scope::User, None, None, dry_run)
}

/// Phase 5 seam (contract, frozen): the existing transactional
/// `arcctl plugins uninstall <vendor> --scope user` route, which removes
/// only ARC's own hook entries and package files for that vendor.
#[allow(dead_code)] // Called by Lane A's `arcctl setup uninstall`.
pub(crate) fn uninstall_user_scope(vendor: VendorId, dry_run: bool) -> ExitCode {
    package::uninstall(vendor, Scope::User, None, dry_run)
}

/// The daemon bounds assembly at 20 s; allow it and the reply.
const TIMEOUT: Duration = Duration::from_secs(25);
const UNSUPPORTED: &str = "PLUGINS_UNSUPPORTED";

#[derive(Debug, Subcommand)]
pub(crate) enum PluginsCommand {
    /// Show detected vendors, their install scope and version, and ARC's coverage
    #[command(
        after_help = "Detection reads documented install locations only; it never changes vendor settings."
    )]
    List {
        /// Print the daemon's catalogue record as JSON
        #[arg(long)]
        json: bool,
    },
    /// Let ARC handle this vendor's hook events again (the default)
    Enable {
        /// A vendor wire id (claude-code, codex, cursor, kiro, ...) or its alias
        #[arg(value_parser = parse_vendor)]
        vendor: VendorId,
    },
    /// Pause ARC for this vendor: its hook passes commands through unchanged
    #[command(after_help = "The hook stays installed. Undo with arcctl plugins enable <vendor>.")]
    Disable {
        /// A vendor wire id (claude-code, codex, cursor, kiro, ...) or its alias
        #[arg(value_parser = parse_vendor)]
        vendor: VendorId,
    },
    /// Probe each installed ARC hook through its execute and observe paths
    Health {
        /// Print the health report as JSON
        #[arg(long)]
        json: bool,
        /// Inspect this project's hook settings instead of HOME's
        #[arg(long, value_name = "DIR")]
        project: Option<PathBuf>,
    },
    /// Generate the vendor's public plugin package; local hooks are not included
    #[command(
        after_help = "Local hook integration is the separate arcctl hooks install <vendor>."
    )]
    Package {
        /// A vendor wire id (claude-code, codex, cursor, kiro, ...) or its alias
        #[arg(value_parser = parse_vendor)]
        vendor: VendorId,
        /// Directory to write the package into
        #[arg(long, value_name = "DIR")]
        out: PathBuf,
        /// Also write the checksum manifest beside the package (DIR.arc-manifest.json)
        #[arg(long)]
        with_manifest: bool,
    },
    /// Install the vendor's native package, or for cursor, grok-build, kiro and command-code its ARC hook entry
    #[command(
        after_help = "Prints the permission and risk notice before any write. The scope defaults to user. Undo with arcctl plugins uninstall <vendor>."
    )]
    Install {
        /// A vendor wire id (claude-code, codex, qwen-code, ...) or its alias
        #[arg(value_parser = parse_vendor)]
        vendor: VendorId,
        #[arg(long, value_enum, default_value = "user")]
        scope: Scope,
        #[arg(long)]
        workspace: Option<PathBuf>,
        /// Install this reviewed package directory instead of generating one
        #[arg(long, value_name = "DIR")]
        package: Option<PathBuf>,
        /// Print the permission and risk notice, and write nothing
        #[arg(long)]
        dry_run: bool,
    },
    /// Remove the vendor's installed ARC package and its settings registration, or its ARC hook entry
    Uninstall {
        /// A vendor wire id (claude-code, codex, qwen-code, ...) or its alias
        #[arg(value_parser = parse_vendor)]
        vendor: VendorId,
        #[arg(long, value_enum, default_value = "user")]
        scope: Scope,
        #[arg(long)]
        workspace: Option<PathBuf>,
        /// Print what would be removed, and write nothing
        #[arg(long)]
        dry_run: bool,
    },
    /// Replace the installed package after verifying its checksums and signature
    #[command(
        after_help = "Nothing is written unless DIR.arc-manifest.json and its signature verify against a pinned key."
    )]
    Update {
        /// A vendor wire id (claude-code, codex, qwen-code, ...) or its alias
        #[arg(value_parser = parse_vendor)]
        vendor: VendorId,
        /// The signed package directory
        #[arg(long, value_name = "DIR")]
        package: PathBuf,
        /// The user-pinned trusted-key file
        #[arg(long, value_name = "FILE")]
        trusted_keys: PathBuf,
        #[arg(long, value_enum)]
        scope: Scope,
        #[arg(long)]
        workspace: Option<PathBuf>,
        /// Verify and print the plan, and write nothing
        #[arg(long)]
        dry_run: bool,
    },
    /// Answer one community adapter's ToolExecutionEnvelope (SDK entry point)
    #[command(
        after_help = "Reads ToolExecutionEnvelope JSON on stdin and writes AdapterPreExecutionResult JSON on stdout."
    )]
    Envelope {
        /// The community adapter id; never an official vendor id
        #[arg(long, value_parser = parse_adapter)]
        adapter: String,
    },
}

/// A community adapter id (`arc_ipc::plugins::sdk`).
fn parse_adapter(value: &str) -> Result<String, String> {
    if wire::sdk::is_community_adapter_id(value) {
        Ok(value.to_owned())
    } else {
        Err(format!(
            "'{value}' is not a community adapter id: use 1-64 lowercase letters, digits and single hyphens, \
starting with a letter, and not an official vendor id ({})",
            crate::hooks::registry::spellings()
        ))
    }
}

/// A registered vendor, by wire id or its one alias (`hooks::registry`).
fn parse_vendor(value: &str) -> Result<VendorId, String> {
    crate::hooks::Vendor::parse(value)
        .map(crate::hooks::Vendor::id)
        .ok_or_else(|| {
            format!(
                "'{value}' is not a vendor ARC installs into; valid names: {}",
                crate::hooks::registry::spellings()
            )
        })
}

pub(crate) fn run(command: PluginsCommand) -> ExitCode {
    let json = match command {
        PluginsCommand::List { json } => json,
        PluginsCommand::Enable { vendor } => return switch::run(vendor, true),
        PluginsCommand::Disable { vendor } => return switch::run(vendor, false),
        PluginsCommand::Health { json, project } => return health::run(json, project.as_deref()),
        PluginsCommand::Package {
            vendor,
            out,
            with_manifest,
        } => return package::run(vendor, &out, with_manifest),
        PluginsCommand::Install {
            vendor,
            scope,
            workspace,
            package,
            dry_run,
        } => {
            return package::install(
                vendor,
                scope,
                workspace.as_deref(),
                package.as_deref(),
                dry_run,
            )
        }
        PluginsCommand::Uninstall {
            vendor,
            scope,
            workspace,
            dry_run,
        } => return package::uninstall(vendor, scope, workspace.as_deref(), dry_run),
        PluginsCommand::Update {
            vendor,
            package,
            trusted_keys,
            scope,
            workspace,
            dry_run,
        } => {
            return package::update(&package::UpdateRequest {
                vendor,
                package: &package,
                trusted_keys: &trusted_keys,
                scope,
                workspace: workspace.as_deref(),
                dry_run,
            })
        }
        PluginsCommand::Envelope { adapter } => return envelope::run(&adapter),
    };
    match list() {
        Ok(value) => {
            if json {
                println!("{value}");
            } else {
                let report = wire::decode_report(&value).expect("validated record");
                print!("{}", render::render(&report));
            }
            // VND-015: positions only; `--json` stdout stays the record.
            let cwd = project_root().map(PathBuf::from);
            for warning in override_scan::list_warnings(cwd.as_deref()) {
                if json {
                    eprintln!("{}", serde_json::json!(warning));
                } else {
                    eprintln!("{}", override_scan::message(&warning));
                }
            }
            ExitCode::SUCCESS
        }
        Err(code) => {
            eprintln!("{code}");
            ExitCode::FAILURE
        }
    }
}

fn project_root() -> Option<String> {
    let cwd = std::env::current_dir().ok()?;
    let text = cwd.to_str()?.to_owned();
    wire::CatalogueRequest {
        project_root: Some(text.clone()),
        ..Default::default()
    }
    .is_valid()
    .then_some(text)
}

fn list() -> Result<serde_json::Value, &'static str> {
    let socket = arc_core::socket_path().map_err(|_| super::DAEMON_UNAVAILABLE)?;
    exchange(&socket, project_root())
}

fn exchange(
    socket: &Path,
    project_root: Option<String>,
) -> Result<serde_json::Value, &'static str> {
    let mut stream = UnixStream::connect(socket).map_err(|_| super::DAEMON_UNAVAILABLE)?;
    for timeout in [
        stream.set_read_timeout(Some(TIMEOUT)),
        stream.set_write_timeout(Some(TIMEOUT)),
    ] {
        timeout.map_err(|_| super::DAEMON_UNAVAILABLE)?;
    }
    // Catalogue information only from the daemon that also serves the list.
    let holder = arc_ipc::client::advertisement::holder(socket, wire::ADVERTISEMENT);
    let info = holder.is_some()
        && arc_ipc::client::advertisement::holder(socket, wire::info::ADVERTISEMENT) == holder;
    let mut request = Request::new(super::request_id(), wire::OPERATION_LIST);
    request.payload = serde_json::json!(wire::CatalogueRequest {
        project_root,
        catalogue_info: info.then_some(true),
    });
    let response =
        arc_ipc::exchange(&mut stream, &request).map_err(|_| super::DAEMON_UNAVAILABLE)?;
    if response.protocol_version != PROTOCOL_VERSION || response.request_id != request.request_id {
        return Err(super::PROTOCOL_INCOMPATIBLE);
    }
    if let Some(error) = &response.error {
        return Err(match error.code.as_str() {
            arc_ipc::ERROR_UNSUPPORTED_CAPABILITY => UNSUPPORTED,
            wire::ERROR_UNAVAILABLE => wire::ERROR_UNAVAILABLE,
            _ => super::IPC_ERROR,
        });
    }
    let value = response
        .result
        .filter(|_| response.status == STATUS_OK)
        .ok_or(super::IPC_ERROR)?;
    wire::decode_report(&value).map_err(|_| super::IPC_ERROR)?;
    Ok(value)
}

#[cfg(test)]
mod vendor_argument_tests {
    use super::*;

    /// Every registered vendor's wire id and the historical `claude`
    /// spelling name it; anything else is refused with the valid names.
    #[test]
    fn vendor_arguments_accept_both_spellings_and_list_valid_names() {
        assert_eq!(parse_vendor("claude"), Ok(VendorId::ClaudeCode));
        for vendor in VendorId::ALL {
            assert_eq!(parse_vendor(vendor.as_str()), Ok(vendor));
        }
        let names = crate::hooks::registry::spellings();
        assert!(names.starts_with("claude, claude-code, codex, cursor, "));
        for refused in ["kiro2", "open-code", "Cursor", "Claude", ""] {
            let message = parse_vendor(refused).unwrap_err();
            assert!(message.ends_with(&names), "{message}");
        }
    }
}

#[cfg(test)]
mod subcommand_tests {
    use super::*;
    use clap::Parser;

    #[derive(Debug, Parser)]
    struct Cli {
        #[command(subcommand)]
        command: PluginsCommand,
    }

    fn parse(args: &[&str]) -> Result<PluginsCommand, clap::Error> {
        Cli::try_parse_from(std::iter::once("plugins").chain(args.iter().copied()))
            .map(|cli| cli.command)
    }

    /// The cycle `phase-2-packages-sdk` command shapes parse with the
    /// `hooks install` flags; a community adapter id that is an official
    /// vendor id, and an update without its trusted-key file, are refused.
    #[test]
    fn package_install_update_and_envelope_commands_parse() {
        let install = parse(&[
            "install",
            "qwen-code",
            "--scope",
            "workspace",
            "--workspace",
            "/w",
            "--package",
            "/p",
            "--dry-run",
        ]);
        assert!(matches!(
            install,
            Ok(PluginsCommand::Install { vendor: VendorId::QwenCode, scope: Scope::Workspace,
                workspace: Some(ref w), package: Some(ref p), dry_run: true })
                if w == Path::new("/w") && p == Path::new("/p")
        ));
        // The advertised local route `arcctl plugins install <vendor>`
        // parses with the user scope by default; an explicit workspace
        // scope still parses.
        assert!(matches!(
            parse(&["install", "cursor"]),
            Ok(PluginsCommand::Install {
                vendor: VendorId::Cursor,
                scope: Scope::User,
                workspace: None,
                package: None,
                dry_run: false
            })
        ));
        assert!(matches!(
            parse(&["uninstall", "kiro"]),
            Ok(PluginsCommand::Uninstall {
                vendor: VendorId::Kiro,
                scope: Scope::User,
                workspace: None,
                dry_run: false
            })
        ));
        assert!(matches!(
            parse(&["uninstall", "grok-build", "--scope", "workspace", "--workspace", "/w"]),
            Ok(PluginsCommand::Uninstall { vendor: VendorId::GrokBuild, scope: Scope::Workspace,
                workspace: Some(ref w), dry_run: false }) if w == Path::new("/w")
        ));
        assert!(parse(&["install", "cursor", "--scope", "system"]).is_err());
        assert!(matches!(
            parse(&["uninstall", "claude", "--scope", "user"]),
            Ok(PluginsCommand::Uninstall {
                vendor: VendorId::ClaudeCode,
                scope: Scope::User,
                workspace: None,
                dry_run: false
            })
        ));
        assert!(matches!(
            parse(&["update", "codex", "--package", "/p", "--trusted-keys", "/k", "--scope", "user"]),
            Ok(PluginsCommand::Update { vendor: VendorId::Codex, ref trusted_keys, .. })
                if trusted_keys == Path::new("/k")
        ));
        assert!(parse(&["update", "codex", "--package", "/p", "--scope", "user"]).is_err());
        assert!(matches!(
            parse(&["package", "codex", "--out", "/o", "--with-manifest"]),
            Ok(PluginsCommand::Package {
                vendor: VendorId::Codex,
                with_manifest: true,
                ..
            })
        ));
        assert!(matches!(
            parse(&["package", "codex", "--out", "/o"]),
            Ok(PluginsCommand::Package {
                with_manifest: false,
                ..
            })
        ));
        assert!(matches!(
            parse(&["envelope", "--adapter", "acme-agent"]),
            Ok(PluginsCommand::Envelope { ref adapter }) if adapter == "acme-agent"
        ));
        for official in ["codex", "claude", "kiro"] {
            assert!(
                parse(&["envelope", "--adapter", official]).is_err(),
                "{official}"
            );
        }
    }
}
