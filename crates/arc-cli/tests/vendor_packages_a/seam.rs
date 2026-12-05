//! The contract seam of this binary: the shared harness drives today's
//! installed Claude Code hook through a real daemon. The lane adds its
//! package tests in sibling modules.
use crate::{
    coordination,
    vendor_lane_support::{existing_hook, Lane},
};

#[test]
fn packages_a_harness_drives_an_existing_installed_hook() {
    let _serial = coordination::serial();
    let lane = Lane::start();
    existing_hook::drive_installed_claude_code_hook(&lane);
}
