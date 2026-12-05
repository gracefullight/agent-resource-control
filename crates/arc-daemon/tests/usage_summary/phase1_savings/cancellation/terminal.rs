//! The user workload must retain the caller's real controlling terminal.
use super::*;

#[test]
fn observation_preserves_controlling_terminal_and_foreground_group_in_both_modes() {
    let _serial = crate::support::serial();
    let f = crate::runtime::Fixture::new();
    let script = f.root.join("terminal-workload.py");
    fs::write(
        &script,
        r#"import os, sys
stage = 'open'
try:
    fd = os.open('/dev/tty', os.O_RDWR)
    stage = 'getsid'
    sid = os.getsid(0)
    stage = 'getpgrp'
    group = os.getpgrp()
    # On macOS /dev/tty is a controlling-terminal proxy: its TIOCGPGRP
    # returns EPERM even for a direct foreground process. The actual PTY
    # slave on stdin supports the foreground-group query.
    stage = 'tcgetpgrp'
    result = '%d %d %d' % (sid, group, os.tcgetpgrp(0))
    os.close(fd)
except OSError as error:
    result = 'error %s: %s' % (stage, error)
with open(os.environ['ARC_TEST_TTY_REPORT'], 'w') as report:
    report.write(result)
sys.exit(0 if not result.startswith('error') else 47)
"#,
    )
    .unwrap();
    let mut daemon = f.spawn_isolated("");
    let mut failures = Vec::new();
    for mode in ["off", "on"] {
        let report = f.root.join(format!("tty-{mode}.txt"));
        let stderr = f.root.join(format!("tty-{mode}.err"));
        let mut command = cli(&f);
        command
            .args([
                "meter",
                "savings",
                "observe",
                "--mode",
                mode,
                "--scope",
                "tty-fixture",
                "--",
                "/usr/bin/python3",
            ])
            .arg(&script)
            .env("ARC_TEST_TTY_REPORT", &report)
            .stdout(Stdio::null())
            .stderr(fs::File::create(&stderr).unwrap());
        let mut observer = Foreground::spawn(command);
        let expected = observer.child.id();
        observer.until_terminal();
        let status = observer.reap();
        let actual = fs::read_to_string(&report).unwrap_or_default();
        let expected = format!("{expected} {expected} {expected}");
        if !status.success() || actual != expected {
            failures.push(format!(
                "{mode}: status {status}, terminal {actual:?}, expected {expected}; stderr {}",
                fs::read_to_string(stderr).unwrap_or_default()
            ));
        }
    }
    daemon.stop(libc::SIGTERM);
    f.report();
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
