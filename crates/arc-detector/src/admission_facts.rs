//! Frozen Phase 4 traffic-polish admission facts (contract
//! `.arc-verify/phase-4-traffic-polish/contract.md`): the job fingerprint
//! of TRF-020/TRF-021 and the exclusive-resource claims of TRF-017.
//!
//! `arcctl` computes both before admission and sends them in the negotiated
//! `traffic.scheduling.v1` carrier (`SchedulingFields::{fingerprint,claims}`).
//! Pure types and validation only: no I/O, digest or command lookup here.
//! A secret (database credential, token) never appears in any field; a
//! resource identity crosses the wire only as a normalized key without
//! credentials and is stored only as a digest and that redacted key.
use serde::{Deserialize, Serialize};

/// The explicit configuration key of the git executable `arcctl` runs for
/// the source-tree identity: an absolute path in `arcctl`'s environment.
/// Unset, relative, missing or failing means the identity is unknown, so the
/// job is never coalesced or superseded. Never a UI input.
pub const GIT_EXECUTABLE_ENV: &str = "ARC_GIT_EXECUTABLE";
/// At most this many claims are sent for one job.
pub const MAX_CLAIMS: usize = 16;
/// The longest normalized claim key, in bytes.
pub const MAX_CLAIM_KEY_BYTES: usize = 256;

fn hex(value: &str, lengths: &[usize]) -> bool {
    lengths.contains(&value.len())
        && value
            .bytes()
            .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// The source tree a job runs against: `git rev-parse HEAD` plus one SHA-256
/// over `git status --porcelain=v2 -z --untracked-files=all` and the size
/// and mtime of every dirty file, read through [`GIT_EXECUTABLE_ENV`].
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SourceTreeIdentity {
    /// 40 (SHA-1) or 64 (SHA-256) lowercase hex digits.
    pub head: String,
    /// 64 lowercase hex digits.
    pub status_digest: String,
}

impl SourceTreeIdentity {
    pub fn is_valid(&self) -> bool {
        hex(&self.head, &[40, 64]) && hex(&self.status_digest, &[64])
    }
}

/// One job's identity (TRF-020, TRF-021). Both digests are 64 lowercase hex
/// digits (SHA-256), computed by `arcctl`.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct JobFingerprint {
    /// Every part: canonical argv, cwd, executable identity, the digest of
    /// the full environment and the project key. Equal digests plus an equal
    /// known source tree make two jobs identical (the coalesce key).
    pub identity_digest: String,
    /// Canonical argv, cwd and project key only (the supersession key).
    pub command_digest: String,
    /// `None` when unknown (outside a repository, unset or failing git):
    /// such a job is never coalesced or superseded.
    #[serde(default)]
    pub source_tree: Option<SourceTreeIdentity>,
    /// `arcctl` observed no controlling TTY and stdin at `/dev/null`. Only
    /// then may a Test or Lint/Typecheck job join a twin.
    pub coalescible_io: bool,
}

impl JobFingerprint {
    pub fn is_valid(&self) -> bool {
        hex(&self.identity_digest, &[64])
            && hex(&self.command_digest, &[64])
            && self
                .source_tree
                .as_ref()
                .is_none_or(SourceTreeIdentity::is_valid)
    }
}

/// The kind of an exclusive local resource (TRF-017 items 1-3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ResourceKind {
    /// A local TCP port: the key is its decimal number.
    Port,
    /// A test database: the key is `scheme://host:port/database`, never a
    /// user, password or query.
    TestDatabase,
    /// An emulator or simulator: the key is its UDID, serial or AVD name.
    Device,
}

impl ResourceKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Port => "port",
            Self::TestDatabase => "test_database",
            Self::Device => "device",
        }
    }
}

/// One exclusive-resource claim extracted before admission.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ResourceClaim {
    pub kind: ResourceKind,
    /// The normalized, credential-free key; it is also the redacted display key.
    pub key: String,
}

impl ResourceClaim {
    /// Bounded printable ASCII with no whitespace and no `@`, so a
    /// credential-bearing URL can never pass; a port is 1-65535.
    pub fn is_valid(&self) -> bool {
        let printable = !self.key.is_empty()
            && self.key.len() <= MAX_CLAIM_KEY_BYTES
            && self.key.bytes().all(|b| b.is_ascii_graphic() && b != b'@');
        printable
            && match self.kind {
                ResourceKind::Port => self
                    .key
                    .parse::<u16>()
                    .is_ok_and(|port| port >= 1 && port.to_string() == self.key),
                ResourceKind::TestDatabase => self.key.contains("://"),
                ResourceKind::Device => true,
            }
    }
}

/// Every claim valid, distinct and at most [`MAX_CLAIMS`].
pub fn valid_claims(claims: &[ResourceClaim]) -> bool {
    claims.len() <= MAX_CLAIMS
        && claims.iter().all(ResourceClaim::is_valid)
        && claims
            .iter()
            .enumerate()
            .all(|(i, claim)| !claims[..i].contains(claim))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fingerprints_and_claims_validate_their_frozen_shapes() {
        let digest = "a".repeat(64);
        let mut fingerprint = JobFingerprint {
            identity_digest: digest.clone(),
            command_digest: digest.clone(),
            source_tree: None,
            coalescible_io: true,
        };
        assert!(fingerprint.is_valid());
        fingerprint.source_tree = Some(SourceTreeIdentity {
            head: "b".repeat(40),
            status_digest: digest.clone(),
        });
        assert!(fingerprint.is_valid());
        fingerprint.command_digest = "A".repeat(64);
        assert!(!fingerprint.is_valid());

        let claim = |kind, key: &str| ResourceClaim {
            kind,
            key: key.into(),
        };
        assert!(claim(ResourceKind::Port, "3000").is_valid());
        for port in ["0", "65536", "03000", "", "x"] {
            assert!(!claim(ResourceKind::Port, port).is_valid(), "{port}");
        }
        assert!(claim(
            ResourceKind::TestDatabase,
            "postgres://localhost:5432/app_test"
        )
        .is_valid());
        assert!(!claim(ResourceKind::TestDatabase, "postgres://u:p@localhost/app").is_valid());
        assert!(claim(ResourceKind::Device, "emulator-5554").is_valid());
        assert!(!claim(ResourceKind::Device, "a b").is_valid());
        let one = claim(ResourceKind::Port, "3000");
        assert!(valid_claims(std::slice::from_ref(&one)));
        assert!(!valid_claims(&[one.clone(), one]));
        assert_eq!(
            serde_json::to_value(claim(ResourceKind::TestDatabase, "sqlite:///x")).unwrap(),
            serde_json::json!({"kind": "test_database", "key": "sqlite:///x"})
        );
    }
}
