//! One file per vendor that gained its adapter in phase 2. Each file's
//! `descriptor()` is the only place that vendor's declaration lives, so
//! parallel lanes promoting different vendors never touch the same file.
//! `descriptors::descriptor` dispatches here by `VendorId`.
pub(super) mod antigravity;
pub(super) mod command_code;
pub(super) mod deepseek_harness;
pub(super) mod grok_build;
pub(super) mod kiro;
pub(super) mod opencode;
pub(super) mod pi;
pub(super) mod qwen_code;
