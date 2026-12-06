//! ARC's user LaunchAgent (SRS §7.1 item 4, §7.4): a handwritten plist and
//! the two launchctl calls ARC ever makes, both through the configured
//! launchctl and both in the user's `gui/<uid>` domain:
//! `bootstrap gui/<uid> <plist>` and `bootout gui/<uid>/dev.arc.daemon`.
//! No sudo, no system domain, no other label.
use super::paths::{SetupPaths, LABEL};
use std::{path::Path, process::Command};

/// launchctl's exit status for "No such process": the service is not
/// loaded, so a bootout has nothing to stop.
const NOT_LOADED: i32 = 3;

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

fn escape(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// A launchctl call that did not succeed: the exact command and its output.
#[derive(Debug)]
pub(super) struct Refused {
    pub(super) command: String,
    pub(super) detail: String,
}

impl Refused {
    pub(super) fn sentence(&self) -> String {
        if self.detail.is_empty() {
            format!("`{}` failed", self.command)
        } else {
            format!("`{}` failed: {}", self.command, self.detail)
        }
    }
}

fn launchctl(paths: &SetupPaths, args: &[&str]) -> Result<(), (Option<i32>, Refused)> {
    let command = format!("{} {}", paths.launchctl.display(), args.join(" "));
    let refused = |code, detail: String| {
        Err((
            code,
            Refused {
                command: command.clone(),
                detail,
            },
        ))
    };
    let output = match Command::new(&paths.launchctl).args(args).output() {
        Ok(output) => output,
        Err(error) => return refused(None, error.to_string()),
    };
    if output.status.success() {
        return Ok(());
    }
    let mut detail = String::from_utf8_lossy(&output.stderr).trim().to_owned();
    if detail.is_empty() {
        detail = String::from_utf8_lossy(&output.stdout).trim().to_owned();
    }
    detail.truncate(400);
    match output.status.code() {
        Some(code) => refused(Some(code), format!("exit {code}{}", tail(&detail))),
        None => refused(None, format!("terminated by a signal{}", tail(&detail))),
    }
}

fn tail(detail: &str) -> String {
    if detail.is_empty() {
        String::new()
    } else {
        format!(" ({})", detail.replace('\n', " "))
    }
}

/// `launchctl bootstrap gui/<uid> <plist>`.
pub(super) fn bootstrap(paths: &SetupPaths, plist: &Path) -> Result<(), Refused> {
    let plist = plist.display().to_string();
    launchctl(paths, &["bootstrap", &paths.domain(), &plist]).map_err(|(_, refused)| refused)
}

/// `launchctl bootout gui/<uid>/dev.arc.daemon`; a service that is not
/// loaded counts as booted out.
pub(super) fn bootout(paths: &SetupPaths) -> Result<(), Refused> {
    match launchctl(paths, &["bootout", &paths.service()]) {
        Ok(()) | Err((Some(NOT_LOADED), _)) => Ok(()),
        Err((_, refused)) => Err(refused),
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
    }
}
