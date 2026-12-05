//! Lane A: the install notice facts of the Cursor Guard grade (contract
//! D1-D2). They replace the default Cursor entry's command, visibility and
//! change lines and add the "Can block" line, so the VND-008 notice
//! describes everything the Guard install writes before the first write.

/// The Guard grade's notice lines.
pub(crate) struct GuardFacts {
    /// The `beforeShellExecution` hook command, with the quoted executable.
    pub(crate) command: String,
    pub(crate) see: &'static str,
    pub(crate) change: &'static str,
    /// The deny and its redirect, and the fail-open cases.
    pub(crate) block: &'static str,
}

/// The facts for the quoted `executable`.
pub(crate) fn facts(executable: &str) -> Option<GuardFacts> {
    Some(GuardFacts {
        command: format!(
            "{} (beforeShellExecution; replaces the ARC preToolUse rewrite entry)",
            super::cursor::guard_install::guard_command(executable)
        ),
        see: "the JSON event Cursor sends before each Shell command runs (conversation id, working directory and command).",
        change: "nothing: the Guard never rewrites a command. Every Shell command it does not block runs unchanged.",
        block: "a local build, test, lint, typecheck, dev-server or watch Shell command, only while the ARC daemon is running, ARC is enabled for Cursor, the Governor is not paused and ARC does not resolve Cursor to Observe. The denial tells the agent to run `<arcctl> exec -- <the same command>` instead. Already-managed arcctl commands, remote and unrecognised commands, and every case where the daemon cannot be asked are allowed unchanged.",
    })
}
