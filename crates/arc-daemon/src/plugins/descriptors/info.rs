//! Lane C: per-vendor catalogue information (VND-011 item 1; SRS §5.6
//! L466), served only to a request that negotiates
//! `plugins.catalogue.info.v1`. Name is the descriptor's `display_name`.
//!
//! Sources: the executables and hook events of the cited vendor fact table
//! in `docs/requirements/closing.md` ("Vendor fact table"). The table has no
//! operating-system column, so `vendor_os` is what the official pages it
//! cites state (read 2026-11-27), and is empty where they name none:
//! - Claude Code: code.claude.com/docs/en/quickstart, install commands for
//!   "macOS, Linux, WSL" and Windows PowerShell/CMD.
//! - Codex: learn.chatgpt.com/docs/codex/cli, "Install the Codex CLI with
//!   the standalone installer for macOS and Linux" (Windows not stated).
//! - Cursor: cursor.com/docs/cli/overview, "Install (macOS, Linux, WSL)"
//!   and "Install (Windows PowerShell)".
//! - Antigravity: antigravity.google/docs/getting-started, "macOS 12
//!   (Monterey)+, Windows 10 (64-bit)+, or Linux".
//! - Kiro: kiro.dev/docs/cli, "Install on macOS, Linux, or Windows".
//! - Qwen Code: github.com/QwenLM/qwen-code, "Linux / macOS" and "Windows"
//!   install sections.
//! - OpenCode: opencode.ai/v2/docs, CLI downloads for macOS, Windows, Linux.
//! - Grok Build, Pi and Command Code: the cited pages name no OS. DeepSeek
//!   Harness: not verified (closing.md). All four are empty.
//!
//! Every vendor has an ARC adapter, so every call to action is ARC's own
//! runnable install command, spelt with the vendor's CLI spelling (`claude`
//! for Claude Code, the wire id otherwise). `arc_tested_os` is macOS, where
//! the adapters' tests run (`arc-platform` ships macOS alone; DEC-024 item 2,
//! Linux and Windows, is EXTERNAL), and only where the vendor's own page
//! names macOS; a vendor whose page names no OS claims no tested OS.
use arc_ipc::plugins::{CallToAction, CallToActionKind, CatalogueInfo, OsName, VendorId};
use OsName::{Linux, Macos, Windows};

/// The call to action of a vendor ARC has no adapter for; none remains.
#[cfg(test)]
pub(crate) const NO_ADAPTER_ACTION: &str =
    "No ARC adapter; ARC writes no hook configuration for this vendor";
const ALL: &[OsName] = &[Macos, Linux, Windows];

/// The permission notice of a hook-file adapter: the file, the tool, what the
/// hook sees and what it can change. Same facts as `arcctl hooks install`.
fn adapter_permissions(file: &str, event: &str, tool: &str, session: &str) -> String {
    format!(
        "Adds one {event} entry for the {tool} tool to {file} in the chosen scope. The hook \
         runs on every {tool} tool call and sees the command, working directory and {session}. \
         It can replace a build or test command with ARC's hook-exec command; every other \
         command passes through unchanged."
    )
}

/// The permission notice of a blocking adapter: it never changes a command.
fn guard_permissions(file: &str, event: &str, tool: &str) -> String {
    format!(
        "Adds ARC's {event} hook to {file} in the chosen scope. The hook runs on every {tool} \
         call and sees the command, working directory and session id. It can block a build or \
         test command and name the ARC command that runs it instead; it never changes a \
         command, and every other command passes through unchanged."
    )
}

/// The permission notice of a generated extension file.
fn extension_permissions(file: &str, event: &str) -> String {
    format!(
        "Writes one ARC-owned file, {file}, in the chosen scope; uninstall removes it. Its \
         {event} handler runs on every shell command and sees the command and working \
         directory. It can replace a build or test command with ARC's hook-exec command; \
         every other command passes through unchanged."
    )
}

fn adapter(
    vendor: VendorId,
    summary: &str,
    vendor_os: &[OsName],
    permissions: String,
) -> CatalogueInfo {
    let spelling = match vendor {
        VendorId::ClaudeCode => "claude",
        _ => vendor.as_str(),
    };
    CatalogueInfo {
        summary: summary.into(),
        vendor_os: vendor_os.to_vec(),
        arc_tested_os: if vendor_os.contains(&Macos) {
            vec![Macos]
        } else {
            Vec::new()
        },
        permission_description: permissions,
        call_to_action: CallToAction {
            kind: CallToActionKind::InstallCommand,
            text: format!("arcctl hooks install {spelling} --scope user"),
        },
    }
}

pub(crate) fn catalogue_info(vendor: VendorId) -> Option<CatalogueInfo> {
    let info = match vendor {
        VendorId::ClaudeCode => adapter(
            vendor,
            "Anthropic's coding agent, run as `claude`. ARC's adapter handles PreToolUse Bash \
             calls and observes session start and end.",
            ALL,
            adapter_permissions(".claude/settings.json", "PreToolUse", "Bash", "session id"),
        ),
        VendorId::Codex => adapter(
            vendor,
            "OpenAI's coding agent, run as `codex`. ARC's adapter handles PreToolUse Bash calls.",
            &[Macos, Linux],
            adapter_permissions(".codex/hooks.json", "PreToolUse", "Bash", "session id"),
        ),
        VendorId::Cursor => adapter(
            vendor,
            "Cursor's agent CLI, run as `agent`. ARC's adapter handles preToolUse Shell calls.",
            ALL,
            adapter_permissions(
                ".cursor/hooks.json",
                "preToolUse",
                "Shell",
                "conversation id",
            ),
        ),
        VendorId::Antigravity => adapter(
            vendor,
            "Google's agent, run as `agy`. ARC's adapter handles PreToolUse run_command calls.",
            &[Macos, Windows, Linux],
            adapter_permissions(
                "~/.gemini/config/hooks.json or .agents/hooks.json",
                "PreToolUse",
                "run_command",
                "conversation id",
            ),
        ),
        VendorId::GrokBuild => adapter(
            vendor,
            "xAI's coding agent, run as `grok`. ARC's adapter handles PreToolUse \
             run_terminal_command calls.",
            &[],
            adapter_permissions(
                ".grok/hooks/arc.json",
                "PreToolUse",
                "run_terminal_command",
                "session id",
            ),
        ),
        VendorId::Kiro => adapter(
            vendor,
            "Kiro's agent CLI, run as `kiro-cli`. ARC's adapter blocks PreToolUse build and \
             test commands and names the ARC command to run instead.",
            ALL,
            guard_permissions(".kiro/hooks/arc-guard.json", "PreToolUse", "tool"),
        ),
        VendorId::QwenCode => adapter(
            vendor,
            "Qwen's coding agent, run as `qwen`. ARC's adapter handles PreToolUse \
             run_shell_command calls.",
            ALL,
            adapter_permissions(
                ".qwen/settings.json",
                "PreToolUse",
                "run_shell_command",
                "session id",
            ),
        ),
        VendorId::DeepseekHarness => adapter(
            vendor,
            "DeepSeek's agent harness, run as `dsh`. ARC's Cordis plugin blocks \
             tools/pre-execute build and test commands and names the ARC command to run instead.",
            &[],
            guard_permissions(
                "$DSH_HOME/cordis.patch.yml, with its plugin file under $DSH_HOME/arc-guard,",
                "tools/pre-execute",
                "tool",
            ),
        ),
        VendorId::Pi => adapter(
            vendor,
            "Pi's coding agent, run as `pi`. ARC's generated extension handles tool_call shell \
             commands.",
            &[],
            extension_permissions(".pi/extensions/arc-pi.ts", "tool_call"),
        ),
        VendorId::CommandCode => adapter(
            vendor,
            "Command Code's agent, run as `cmd`. ARC's adapter blocks PreToolUse build and test \
             commands and names the ARC command to run instead.",
            &[],
            guard_permissions(".commandcode/settings.json", "PreToolUse", "tool"),
        ),
        VendorId::Opencode => adapter(
            vendor,
            "OpenCode's agent, run as `opencode`. ARC's generated plugin handles \
             shell.hook(\"create.before\") commands.",
            ALL,
            extension_permissions(
                ".opencode/plugins/arc-opencode.ts",
                "shell.hook(\"create.before\")",
            ),
        ),
    };
    Some(info)
}

#[cfg(test)]
#[path = "info_tests.rs"]
mod tests;
