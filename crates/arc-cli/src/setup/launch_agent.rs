//! ARC's user LaunchAgent (SRS §7.1 item 4, §7.4): a handwritten plist and
//! the two launchctl calls setup makes, through the shared
//! `arc_platform::launchctl` wrapper, in the user's `gui/<uid>` domain:
//! `bootstrap gui/<uid> <plist>` and `bootout gui/<uid>/dev.arc.daemon`.
//! No sudo, no system domain, no other label.
//!
//! Switch catalogue Lane B (`startup.desktop`, SRS 15.5 L2152): the desktop
//! app's login item `dev.arc.desktop`, written only when `setup install
//! --desktop-app <APP>` names the installed app. launchd loads it from
//! `~/Library/LaunchAgents` at the next login and runs `/usr/bin/open
//! <APP>` once (RunAtLoad); install never bootstraps it, so installing
//! opens no window. Uninstall boots it out (a service that is not loaded
//! counts as booted out) and removes it; the running app is not stopped.
use super::paths::{SetupPaths, LABEL};
use arc_platform::launchctl::NOT_LOADED;
use std::path::Path;

/// The plist: Label, ProgramArguments (the installed daemon), RunAtLoad,
/// a background process type and, when the database or socket path is
/// overridden, the same overrides so the login service serves the database
/// this install initialized.
pub(super) fn plist(paths: &SetupPaths) -> String {
    let mut text = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n\
         <plist version=\"1.0\">\n<dict>\n",
    );
    text.push_str(&format!(
        "\t<key>Label</key>\n\t<string>{LABEL}</string>\n\
         \t<key>ProgramArguments</key>\n\t<array>\n\t\t<string>{}</string>\n\t</array>\n\
         \t<key>RunAtLoad</key>\n\t<true/>\n\
         \t<key>ProcessType</key>\n\t<string>Background</string>\n",
        escape(&paths.daemon().display().to_string())
    ));
    if !paths.environment.is_empty() {
        text.push_str("\t<key>EnvironmentVariables</key>\n\t<dict>\n");
        for (name, value) in &paths.environment {
            text.push_str(&format!(
                "\t\t<key>{name}</key>\n\t\t<string>{}</string>\n",
                escape(&value.display().to_string())
            ));
        }
        text.push_str("\t</dict>\n");
    }
    text.push_str("</dict>\n</plist>\n");
    text
}

/// The desktop login item: Label, `/usr/bin/open <app>`, RunAtLoad, an
/// interactive process type.
pub(super) fn desktop_plist(app: &Path) -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n\
         <plist version=\"1.0\">\n<dict>\n\
         \t<key>Label</key>\n\t<string>{}</string>\n\
         \t<key>ProgramArguments</key>\n\t<array>\n\t\t<string>/usr/bin/open</string>\n\t\t<string>{}</string>\n\t</array>\n\
         \t<key>RunAtLoad</key>\n\t<true/>\n\
         \t<key>ProcessType</key>\n\t<string>Interactive</string>\n\
         </dict>\n</plist>\n",
        arc_platform::launchctl::DESKTOP_LABEL,
        escape(&app.display().to_string())
    )
}

/// `launchctl bootout gui/<uid>/dev.arc.desktop`; not loaded counts as
/// booted out.
pub(super) fn bootout_desktop(paths: &SetupPaths) -> Result<(), Refused> {
    match launchctl(paths, &["bootout", &paths.desktop_service()]) {
        Err(refused) if refused.code == Some(NOT_LOADED) => Ok(()),
        result => result,
    }
}

fn escape(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// A launchctl call that did not succeed (the shared `arc_platform`
/// wrapper's refusal: the exact command and its output).
pub(super) use arc_platform::launchctl::Refused;

fn launchctl(paths: &SetupPaths, args: &[&str]) -> Result<(), Refused> {
    arc_platform::launchctl::run(&paths.launchctl, args)
}

/// `launchctl bootstrap gui/<uid> <plist>`.
pub(super) fn bootstrap(paths: &SetupPaths, plist: &Path) -> Result<(), Refused> {
    let plist = plist.display().to_string();
    launchctl(paths, &["bootstrap", &paths.domain(), &plist])
}

/// `launchctl bootout gui/<uid>/dev.arc.daemon`; a service that is not
/// loaded counts as booted out.
pub(super) fn bootout(paths: &SetupPaths) -> Result<(), Refused> {
    match launchctl(paths, &["bootout", &paths.service()]) {
        Err(refused) if refused.code == Some(NOT_LOADED) => Ok(()),
        result => result,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn plist_is_user_scope_and_escapes_paths() {
        let paths = SetupPaths {
            prefix: PathBuf::from("/Users/a&b/Library/Application Support/arc/bin"),
            plist: PathBuf::from("/Users/a&b/Library/LaunchAgents/dev.arc.daemon.plist"),
            launchctl: PathBuf::from("/bin/launchctl"),
            uid: 501,
            database: PathBuf::from("/d/arc.sqlite3"),
            default_database: false,
            state: PathBuf::from("/d/setup-state.json"),
            socket: PathBuf::from("/s/arc.sock"),
            default_socket: true,
            anchor: PathBuf::from("/t/arc-instance-501/daemon.lock"),
            environment: vec![("ARC_DB_PATH", PathBuf::from("/d/<arc>.sqlite3"))],
        };
        let text = plist(&paths);
        assert!(text.contains(
            "<string>/Users/a&amp;b/Library/Application Support/arc/bin/arc-daemon</string>"
        ));
        assert!(
            text.contains("<key>ARC_DB_PATH</key>\n\t\t<string>/d/&lt;arc&gt;.sqlite3</string>")
        );
        assert!(!text.contains("UserName") && !text.contains("/Library/LaunchDaemons"));
        assert_eq!(paths.domain(), "gui/501");
        assert_eq!(paths.service(), "gui/501/dev.arc.daemon");
        let missing = SetupPaths {
            launchctl: PathBuf::from("/nonexistent/launchctl"),
            ..paths
        };
        let refused = bootout(&missing).unwrap_err();
        assert!(refused
            .sentence()
            .starts_with("`/nonexistent/launchctl bootout gui/501/dev.arc.daemon` failed: "));
        assert_eq!(
            missing.desktop_plist(),
            PathBuf::from("/Users/a&b/Library/LaunchAgents/dev.arc.desktop.plist")
        );
        let refused = bootout_desktop(&missing).unwrap_err();
        assert!(refused
            .sentence()
            .starts_with("`/nonexistent/launchctl bootout gui/501/dev.arc.desktop` failed: "));
        let desktop = desktop_plist(Path::new("/Applications/A&B.app"));
        assert!(desktop.contains("<string>dev.arc.desktop</string>"));
        assert!(desktop.contains(
            "<string>/usr/bin/open</string>\n\t\t<string>/Applications/A&amp;B.app</string>"
        ));
        assert!(!desktop.contains("UserName") && !desktop.contains("KeepAlive"));
    }
}
