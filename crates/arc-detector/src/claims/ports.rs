//! Local TCP port claims (TRF-017 item 1).
use super::Claims;
use crate::admission_facts::ResourceKind;

/// Programs whose `-p <N>` is a listening port: dev servers and the test
/// runners that document `-p` as `--port`. Any other `-p` (Go test
/// parallelism, a Cargo package, a pytest plugin) is never a port.
const SHORT_PORT: &[&str] = &[
    "next",
    "nuxt",
    "nuxi",
    "serve",
    "http-server",
    "json-server",
    "hugo",
    "rails",
    "flask",
    "cypress",
];

/// A canonical decimal TCP port 1-65535 (no sign, no leading zero), else `None`.
pub(super) fn port(value: &str) -> Option<String> {
    let port: u16 = value.parse().ok()?;
    (port >= 1 && port.to_string() == value).then(|| value.to_owned())
}

pub(super) fn from_argv(words: &[&str], command: Option<(&str, &[&str])>, claims: &mut Claims) {
    let mut push = |value: &str| {
        if let Some(port) = port(value) {
            claims.push(ResourceKind::Port, port);
        }
    };
    let mut iter = words.iter().skip(1);
    while let Some(word) = iter.next() {
        if *word == "--port" {
            if let Some(value) = iter.next() {
                push(value);
            }
        } else if let Some(value) = word.strip_prefix("--port=") {
            push(value);
        }
    }
    if let Some((name, args)) = command {
        if SHORT_PORT.contains(&name) {
            let mut iter = args.iter();
            while let Some(word) = iter.next() {
                if *word == "-p" {
                    if let Some(value) = iter.next() {
                        push(value);
                    }
                }
            }
        }
    }
}
