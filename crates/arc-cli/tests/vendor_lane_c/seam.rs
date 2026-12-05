//! The contract seam of Lane C: the shared harness drives an existing
//! installed hook, and resolves the bun that Lane C's generated-extension
//! fixtures load through. Lane C adds its vendors' tests in sibling modules.
use crate::{
    child_watchdog, coordination,
    vendor_lane_support::{bun, existing_hook, Lane},
};

#[test]
fn lane_c_harness_drives_an_existing_installed_hook() {
    let _serial = coordination::serial();
    let lane = Lane::start();
    existing_hook::drive_installed_claude_code_hook(&lane);
    // bun runs in the cleared environment from its explicit path.
    let bun = bun();
    let mut version = std::process::Command::new(&bun);
    version
        .arg("--version")
        .env_clear()
        .env("HOME", lane.home())
        .env("PATH", bun.parent().unwrap());
    let output = child_watchdog::output(&mut version, "bun --version").unwrap();
    assert!(output.status.success(), "{output:?}");
    assert!(!output.stdout.is_empty(), "{output:?}");
}
