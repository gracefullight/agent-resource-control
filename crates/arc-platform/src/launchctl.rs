//! The one launchctl wrapper ARC uses (SRS §7.1-§7.2, §7.4; switch-catalogue
//! contract): `arcctl setup` and the daemon's `startup.*` switch effects
//! both call it. Every call goes through the configured launchctl
//! executable (`ARC_LAUNCHCTL`, an absolute path; default `/bin/launchctl`;
//! tests point it at a stub) and targets only the user's `gui/<uid>` domain.
//!
//! `enable`/`disable` (the `startup.daemon` and `startup.desktop` switches):
//! launchctl(1), `enable | disable service-target`: "Enables or disables
//! the service in the requested domain. Once a service is disabled, it
//! cannot be loaded in the specified domain until it is once again enabled.
//! This state persists across boots of the device." (`man 1 launchctl` on
//! macOS; Apple's Xcode man page, mirrored at
//! <https://keith.github.io/xcode-man-pages/launchctl.1.html>). Disabling
//! only prevents a later load; it does not stop a service that is already
//! running (that is `bootout`), so turning a login item OFF never stops the
//! running daemon or app. launchd.plist(5) `Disabled`: the override is kept
//! by launchd outside the plist, so rewriting the plist keeps it.
use std::{
    env,
    io::Read,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{Duration, Instant},
};

/// ARC's daemon LaunchAgent label, the plist's file stem.
pub const DAEMON_LABEL: &str = "dev.arc.daemon";
/// The desktop app's login LaunchAgent label (`startup.desktop`).
pub const DESKTOP_LABEL: &str = "dev.arc.desktop";
/// Explicit launchctl configuration (tests point it at a stub).
pub const LAUNCHCTL_VARIABLE: &str = "ARC_LAUNCHCTL";
pub const DEFAULT_LAUNCHCTL: &str = "/bin/launchctl";
/// launchctl's exit status for "No such process": the service is not loaded.
pub const NOT_LOADED: i32 = 3;

/// The configured launchctl: `ARC_LAUNCHCTL` when set (must be absolute),
/// otherwise `/bin/launchctl`. `Err` names the variable and the fix.
pub fn configured() -> Result<PathBuf, String> {
    let launchctl = match env::var_os(LAUNCHCTL_VARIABLE).filter(|v| !v.is_empty()) {
        Some(path) => PathBuf::from(path),
        None => PathBuf::from(DEFAULT_LAUNCHCTL),
    };
    if launchctl.is_absolute() {
        Ok(launchctl)
    } else {
        Err(format!(
            "{LAUNCHCTL_VARIABLE} must be an absolute path to launchctl; unset it to use {DEFAULT_LAUNCHCTL}."
        ))
    }
}

/// `gui/<uid>`, the only launchd domain ARC uses.
pub fn domain(uid: u32) -> String {
    format!("gui/{uid}")
}

/// `gui/<uid>/<label>`.
pub fn service(uid: u32, label: &str) -> String {
    format!("{}/{label}", domain(uid))
}

/// A launchctl call that did not succeed: the exact command, its exit code
/// (`None` when it could not run or was signalled) and its output.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refused {
    pub command: String,
    pub code: Option<i32>,
    pub detail: String,
    /// True when launchctl could not be started at all.
    pub unavailable: bool,
}

impl Refused {
    pub fn sentence(&self) -> String {
        if self.detail.is_empty() {
            format!("`{}` failed", self.command)
        } else {
            format!("`{}` failed: {}", self.command, self.detail)
        }
    }
}

/// Run `launchctl <args>`; `Ok` only on exit status 0.
pub fn run(launchctl: &Path, args: &[&str]) -> Result<(), Refused> {
    let command = format!("{} {}", launchctl.display(), args.join(" "));
    let refused = |code, detail: String, unavailable| {
        Err(Refused {
            command: command.clone(),
            code,
            detail,
            unavailable,
        })
    };
    let output = match Command::new(launchctl).args(args).output() {
        Ok(output) => output,
        Err(error) => return refused(None, error.to_string(), true),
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
        Some(code) => refused(Some(code), format!("exit {code}{}", tail(&detail)), false),
        None => refused(
            None,
            format!("terminated by a signal{}", tail(&detail)),
            false,
        ),
    }
}

fn tail(detail: &str) -> String {
    if detail.is_empty() {
        String::new()
    } else {
        format!(" ({})", detail.replace('\n', " "))
    }
}

/// The bound on one `enable`/`disable` call. The daemon makes it inside
/// its writer transaction, so a launchctl that hangs is a refusal, never a
/// held database writer (launchctl answers these in milliseconds).
pub const SWITCH_TIMEOUT: Duration = Duration::from_millis(800);

/// Run `launchctl <args>` and wait at most `timeout`; `Ok` only on exit
/// status 0. A call still running at the bound is killed and refused.
pub fn run_within(launchctl: &Path, args: &[&str], timeout: Duration) -> Result<(), Refused> {
    let command = format!("{} {}", launchctl.display(), args.join(" "));
    let refused = |code, detail: String, unavailable| {
        Err(Refused {
            command: command.clone(),
            code,
            detail,
            unavailable,
        })
    };
    let mut child = match Command::new(launchctl)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
    {
        Ok(child) => child,
        Err(error) => return refused(None, error.to_string(), true),
    };
    let end = Instant::now() + timeout;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if Instant::now() < end => std::thread::sleep(Duration::from_millis(2)),
            Ok(None) | Err(_) => {
                let _ = child.kill();
                let _ = child.wait();
                return refused(
                    None,
                    format!("no answer within {} ms", timeout.as_millis()),
                    false,
                );
            }
        }
    };
    if status.success() {
        return Ok(());
    }
    let read = |pipe: Option<&mut dyn Read>| {
        let mut text = String::new();
        if let Some(pipe) = pipe {
            let _ = pipe.take(4096).read_to_string(&mut text);
        }
        text.trim().to_owned()
    };
    let mut detail = read(child.stderr.as_mut().map(|p| p as &mut dyn Read));
    if detail.is_empty() {
        detail = read(child.stdout.as_mut().map(|p| p as &mut dyn Read));
    }
    detail.truncate(400);
    match status.code() {
        Some(code) => refused(Some(code), format!("exit {code}{}", tail(&detail)), false),
        None => refused(
            None,
            format!("terminated by a signal{}", tail(&detail)),
            false,
        ),
    }
}

/// `launchctl enable gui/<uid>/<label>` (persists across boots), bounded
/// by [`SWITCH_TIMEOUT`].
pub fn enable(launchctl: &Path, uid: u32, label: &str) -> Result<(), Refused> {
    run_within(launchctl, &["enable", &service(uid, label)], SWITCH_TIMEOUT)
}

/// `launchctl disable gui/<uid>/<label>` (persists across boots; a running
/// service keeps running), bounded by [`SWITCH_TIMEOUT`].
pub fn disable(launchctl: &Path, uid: u32, label: &str) -> Result<(), Refused> {
    run_within(
        launchctl,
        &["disable", &service(uid, label)],
        SWITCH_TIMEOUT,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn targets_are_user_scope_and_a_missing_launchctl_is_unavailable() {
        assert_eq!(domain(501), "gui/501");
        assert_eq!(service(501, DAEMON_LABEL), "gui/501/dev.arc.daemon");
        assert_eq!(service(501, DESKTOP_LABEL), "gui/501/dev.arc.desktop");
        let refused = disable(Path::new("/nonexistent/launchctl"), 501, DAEMON_LABEL).unwrap_err();
        assert!(refused.unavailable && refused.code.is_none());
        assert!(refused
            .sentence()
            .starts_with("`/nonexistent/launchctl disable gui/501/dev.arc.daemon` failed: "));
        let refused = run(Path::new("/usr/bin/false"), &["enable", "x"]).unwrap_err();
        assert_eq!((refused.code, refused.unavailable), (Some(1), false));
        assert!(run(Path::new("/usr/bin/true"), &["enable", "x"]).is_ok());
        let bounded = Duration::from_secs(60);
        assert!(run_within(Path::new("/usr/bin/true"), &[], bounded).is_ok());
        let refused = run_within(Path::new("/usr/bin/false"), &[], bounded).unwrap_err();
        assert_eq!((refused.code, refused.unavailable), (Some(1), false));
        let refused = run_within(Path::new("/nonexistent/launchctl"), &[], bounded).unwrap_err();
        assert!(refused.unavailable);
        // A launchctl that never answers is killed and refused at the bound.
        let refused =
            run_within(Path::new("/bin/sleep"), &["60"], Duration::from_millis(50)).unwrap_err();
        assert_eq!((refused.code, refused.unavailable), (None, false));
        assert!(refused.detail.starts_with("no answer within 50 ms"));
    }
}
