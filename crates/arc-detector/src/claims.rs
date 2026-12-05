//! TRF-017 exclusive-resource claim extraction (Phase 4 traffic-polish
//! Lane B). Called by `arcctl` before admission with the job's argv, its
//! environment and its classification; the result is sent in
//! `SchedulingFields::claims`.
//!
//! Pure syntax over argv and environment values: no I/O, lookup or `url`
//! crate. Every returned claim satisfies
//! [`crate::admission_facts::valid_claims`]; a value that cannot be read
//! exactly (a malformed port, a URL without host or database, a multi-host
//! or DNS-SRV URL, `booted`) claims nothing, so an unverifiable claim never
//! blocks a job. Credentials, queries and fragments are dropped before a
//! key is built.
//!
//! - Ports ([`ports`]): `--port N` and `--port=N` anywhere in argv; `-p N`
//!   only for an explicit allowlist of dev servers and test runners whose
//!   `-p` is a port (never `go test -p`, `cargo -p` or `pytest -p`); the
//!   `PORT` environment variable.
//! - Test databases ([`database`]): `DATABASE_URL`, `TEST_DATABASE_URL`,
//!   normalized to `scheme://host:port/database`.
//! - Devices ([`devices`]): `xcodebuild -destination ...id=`, `xcrun simctl
//!   <verb> <udid>`, `adb -s`, `flutter -d` and `emulator -avd`, and the
//!   `ANDROID_SERIAL` environment variable.
//!
//! Environment claims count only for Test and dev-server classes: a
//! variable exported to every shell never serializes unrelated builds. An
//! unrecognized command claims nothing.
use crate::{
    admission_facts::{ResourceClaim, ResourceKind, MAX_CLAIMS},
    Classification, JobClass,
};
use std::{ffi::OsString, path::Path};

mod database;
mod devices;
mod ports;
#[cfg(test)]
mod tests;

/// The claims of one job; empty when none is recognized.
pub fn extract(
    argv: &[OsString],
    env: &[(OsString, OsString)],
    classification: &Classification,
) -> Vec<ResourceClaim> {
    let words: Option<Vec<&str>> = argv.iter().map(|word| word.to_str()).collect();
    let words = words.unwrap_or_default();
    let mut claims = Claims::default();
    let command = command(&words);
    ports::from_argv(&words, command, &mut claims);
    devices::from_argv(command, &mut claims);
    if matches!(
        classification.classification,
        JobClass::Test | JobClass::DevServer
    ) {
        let var = |name: &str| {
            env.iter()
                .rev()
                .find(|(key, _)| key == name)
                .and_then(|(_, value)| value.to_str())
        };
        if let Some(port) = var("PORT").and_then(ports::port) {
            claims.push(ResourceKind::Port, port);
        }
        for name in ["DATABASE_URL", "TEST_DATABASE_URL"] {
            if let Some(key) = var(name).and_then(database::normalize) {
                claims.push(ResourceKind::TestDatabase, key);
            }
        }
        if let Some(serial) = var("ANDROID_SERIAL").and_then(devices::device) {
            claims.push(ResourceKind::Device, serial);
        }
    }
    claims.0
}

/// Distinct valid claims in extraction order, at most [`MAX_CLAIMS`].
#[derive(Default)]
pub(crate) struct Claims(Vec<ResourceClaim>);

impl Claims {
    pub(crate) fn push(&mut self, kind: ResourceKind, key: String) {
        let claim = ResourceClaim { kind, key };
        if claim.is_valid() && self.0.len() < MAX_CLAIMS && !self.0.contains(&claim) {
            self.0.push(claim);
        }
    }
}

/// The program's file name and its arguments, after one package-runner
/// head (`npx`, `bunx`, `pnpx`) that only launches the next word.
pub(crate) fn command<'a>(words: &'a [&'a str]) -> Option<(&'a str, &'a [&'a str])> {
    let (program, rest) = words.split_first()?;
    let name = Path::new(program).file_name()?.to_str()?;
    match name {
        "npx" | "bunx" | "pnpx" => {
            let rest: &[&str] = match rest.split_first() {
                Some((flag, after)) if *flag == "--yes" || *flag == "-y" => after,
                _ => rest,
            };
            command(rest)
        }
        _ => Some((name, rest)),
    }
}
