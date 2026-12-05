//! The adapters of the eight vendors added after Claude Code, Codex and
//! Cursor, one module each (contract
//! `.arc-verify/phase-2-vendor-adapters/contract.md`). A module owns every
//! fact and behaviour of its vendor; shared code reaches it only through
//! `registry::VendorAdapter`. A stub keeps the trait defaults: install and
//! uninstall refuse as not yet supported and write nothing, and `hooks run`
//! passes the event through unchanged. Lane A owns `qwen_code`,
//! `grok_build` and `antigravity`; Lane B `kiro`, `command_code` and
//! `deepseek_harness`; Lane C `pi` and `opencode`.
#[path = "vendors/antigravity.rs"]
pub(crate) mod antigravity;
#[path = "vendors/command_code.rs"]
pub(crate) mod command_code;
#[path = "vendors/deepseek_harness.rs"]
pub(crate) mod deepseek_harness;
#[path = "vendors/grok_build.rs"]
pub(crate) mod grok_build;
#[path = "vendors/kiro.rs"]
pub(crate) mod kiro;
#[path = "vendors/opencode.rs"]
pub(crate) mod opencode;
#[path = "vendors/pi.rs"]
pub(crate) mod pi;
#[path = "vendors/qwen_code.rs"]
pub(crate) mod qwen_code;
