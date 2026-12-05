//! AT-SWP-03 and 13 on the suite's daemon with the offline browser stubs of
//! `sweep_browsers` (macOS only, like their own target: a profile is proven
//! created by its command only where the start token is wall time).
use crate::{browser_lab::Lab, child_watchdog, ledger::Identity, native, suite::Kept};
use serde_json::Value;
use std::{fs, path::PathBuf};

pub struct Browsers {
    /// AT-SWP-03: the default-profile Chrome, running, and its root.
    chrome: native::OwnedChild,
    root: PathBuf,
    /// AT-SWP-03: a reused folder no command created (no provenance).
    reused: PathBuf,
    /// AT-SWP-13: one dedicated profile; one session ended, `other` runs.
    shared: PathBuf,
    other: native::OwnedChild,
    /// Eligible: a dedicated agent profile whose session ended.
    decoy: PathBuf,
}

pub fn browsers(lab: &Lab, kept: &mut Kept) -> Browsers {
    let chrome = lab.personal_browser();
    let root = lab.home.join("Library/Application Support/Google/Chrome");
    fs::write(root.join("Default/History"), vec![7u8; 1 << 20]).unwrap();
    // An agent pointing a browser at the personal root is not a birth.
    lab.browser(&[Lab::profile_arg(&root)]);
    let reused = lab.existing_directory("user-folder", 1 << 19);
    lab.browser(&[Lab::profile_arg(&reused)]);
    let shared = lab.path("shared-profile");
    lab.browser(&[Lab::profile_arg(&shared)]);
    let other = lab.live_session_browser(&[Lab::profile_arg(&shared)]);
    let decoy = lab.path("agent-profile");
    lab.browser(&[Lab::profile_arg(&decoy)]);
    kept.add("AT-SWP-03 personal Chrome profile", &root);
    kept.add("AT-SWP-03 reused folder", &reused);
    kept.add("AT-SWP-13 shared profile", &shared);
    Browsers {
        chrome,
        root,
        reused,
        shared,
        other,
        decoy,
    }
}

impl Browsers {
    /// One browser pass removes only the decoy; the personal root is listed
    /// as personal (never agent-owned), the reused folder as unverified and
    /// the shared profile as `shared lease`.
    pub fn pass(&self, lab: &Lab) {
        let result = lab.deletes(1);
        assert_eq!(result["deleted"], 1, "{result}");
        assert!(!self.decoy.exists(), "the decoy is removed");
        let personal = lab.entry("Google/Chrome").expect("the personal root");
        assert_eq!(
            (
                &personal["catalogue_class"],
                &personal["resource_type"],
                &personal["protection_reason"]
            ),
            (
                &Value::from("personal"),
                &Value::from("personal_browser_profile"),
                &Value::from("personal browser profile")
            ),
            "{personal}"
        );
        let unverified = lab.entry("user-folder").expect("the reused folder");
        assert_eq!(
            unverified["protection_reason"], "ownership_unverified",
            "{unverified}"
        );
        assert_eq!(lab.ledger(&self.reused)["level"], "UNKNOWN");
        let shared = lab.entry("shared-profile").expect("the shared profile");
        assert_eq!(shared["protection_reason"], "shared lease", "{shared}");
        let inventory = lab.inventory();
        for entry in inventory["entries"].as_array().unwrap() {
            if entry["catalogue_class"] == "agent-owned" {
                let masked = entry["masked_path"].as_str().unwrap();
                assert!(!masked.ends_with("Google/Chrome"), "{inventory}");
            }
        }
    }

    pub fn protected(&self) -> Vec<Identity> {
        [&self.root, &self.reused, &self.shared]
            .map(|path| Identity::Path(path.clone()))
            .to_vec()
    }

    pub fn decoys(&self) -> Vec<Identity> {
        vec![Identity::Path(self.decoy.clone())]
    }

    /// Stop the personal browser and end the other session.
    pub fn finish(mut self, lab: &Lab) {
        fs::write(lab.home.join("stop-personal"), b"").unwrap();
        child_watchdog::wait_child(&mut self.chrome.child, "personal browser").unwrap();
        drop(self.other.child.stdin.take());
        child_watchdog::wait_child(&mut self.other.child, "session B").unwrap();
    }
}
