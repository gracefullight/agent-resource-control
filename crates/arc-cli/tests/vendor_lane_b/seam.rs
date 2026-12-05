//! The contract seam of Lane B: the shared harness drives an existing
//! installed hook. Lane B adds its vendors' tests in sibling modules.
use crate::{
    coordination,
    vendor_lane_support::{existing_hook, Lane},
};

#[test]
fn lane_b_harness_drives_an_existing_installed_hook() {
    let _serial = coordination::serial();
    let lane = Lane::start();
    existing_hook::drive_installed_claude_code_hook(&lane);
}
