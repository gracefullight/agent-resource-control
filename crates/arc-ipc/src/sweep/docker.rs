//! Lane B wire types: Local Docker Sweep (SRS 12.15, SWP-032..035).
//! Wave 1 (contract) fixes the `sweep.docker_status` reply, the
//! unavailable reasons and their user text; Lane B owns this file from
//! wave 2 and may extend it compatibly.
//!
//! Phase-3-closeout contract (wave 1): the inventory fields of a container
//! ARC created (SWP-025), [`CandidateOrigin`] and the anonymous volume
//! names recorded with it, checked by [`valid_container_fields`]. Wave 1
//! publishes them absent; Lane B fills them.
use super::{decode, MAX_RESULT_BYTES};
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// The compatibility re-check period (SWP-032).
pub const CHECK_PERIOD_MS: u64 = 24 * 60 * 60 * 1000;
pub const IMAGE_DAYS: u64 = 30;
pub const CONTAINER_DAYS: u64 = 30;
pub const VOLUME_DAYS: u64 = 90;
pub const BUILD_CACHE_DAYS: u64 = 30;
/// The label that excludes any Docker resource.
pub const PROTECT_LABEL: &str = "arc.protect=true";

/// Protection reasons recorded in the ledger and shown in Activity.
pub const PROTECTION_PROTECTED_LABEL: &str = "protected label";
pub const PROTECTION_COMPOSE_RUNNING: &str = "Compose service running";
pub const PROTECTION_RUNNING_CONTAINER: &str = "used by running container";
pub const PROTECTION_NAMED_VOLUME: &str = "named volume switch off";
/// A stopped container still references the image or volume (Lane B).
pub const PROTECTION_CONTAINER_REFERENCE: &str = "used by container";
/// `sweeper.docker` was turned OFF between the claim and the delete.
pub const PROTECTION_SWITCH_OFF: &str = "sweeper.docker off";

/// `gate` of a Docker pass that did not run (`RunResult::gate`).
pub const GATE_UNAVAILABLE: &str = "docker unavailable";
pub const GATE_SWITCH_OFF: &str = "sweeper.docker off";
pub const GATE_SWEEPER_OFF: &str = "sweeper off";

/// Ledger `resource_type` values. A volume's identity is `name@CreatedAt`,
/// so a re-created volume of the same name is a new resource; images and
/// containers use the engine's id.
pub const RESOURCE_IMAGE: &str = "docker_image";
pub const RESOURCE_CONTAINER: &str = "docker_container";
pub const RESOURCE_VOLUME: &str = "docker_volume";
pub const RESOURCE_BUILD_CACHE: &str = "docker_build_cache";
/// Activity catalogue classes.
pub const CLASS_IMAGE: &str = "docker image";
pub const CLASS_CONTAINER: &str = "docker container";
pub const CLASS_ANONYMOUS_VOLUME: &str = "docker anonymous volume";
pub const CLASS_NAMED_VOLUME: &str = "docker named volume";
pub const CLASS_BUILD_CACHE: &str = "docker build cache";
/// Last-use evidence labels (SWP-035); every Docker last use is Estimated.
pub const EVIDENCE_FIRST_OBSERVED: &str = "first observed by ARC";
pub const EVIDENCE_CONTAINER_HISTORY: &str = "container history";
pub const EVIDENCE_ARC_JOB: &str = "ARC Job docker build/run";
pub const EVIDENCE_CONTAINER_STATE: &str = "container stopped";
pub const EVIDENCE_BUILD_CACHE: &str = "BuildKit last use";

/// The BuildKit filter: entries unused for [`BUILD_CACHE_DAYS`].
pub fn build_cache_until() -> String {
    format!("until={}h", BUILD_CACHE_DAYS * 24)
}

/// SWP-025: the catalogue classes of a container ARC created and of the
/// anonymous volumes recorded with it. Their rule differs from the engine
/// rules above: eligible once the owning Job has ended, not after N days.
pub const CLASS_ARC_CONTAINER: &str = "docker ARC-created container";
pub const CLASS_ARC_VOLUME: &str = "docker ARC-created anonymous volume";
/// The last-use evidence of an ARC-created container or its volume.
pub const EVIDENCE_ARC_JOB_ENDED: &str = "ARC Job ended";
/// A stopped container created inside the window of a Job whose `docker
/// run` ARC captured, without the captured id: a time-window match only,
/// INFERRED ownership, inventory only.
pub const PROTECTION_ORIGIN_INFERRED: &str = "ARC origin inferred only";

/// SWP-025 evidence handoff. For a DET-011-classified local `docker run`,
/// `arcctl exec` creates `<ARC data dir>/ARTIFACTS_DIR/<job id>/` (owner
/// only) and adds `--cidfile <that dir>/CIDFILE` to the Job's own Docker CLI
/// call; the daemon reads the id after the Job has ended. Documented facts
/// relied on:
/// - `docker run --cidfile`: "Write the container ID to the file"; Docker
///   "attempt[s] to create a new file and write the container ID to it" and
///   returns an error if the file exists
///   (<https://docs.docker.com/reference/cli/docker/container/run/>).
/// - `docker container create --cidfile`: "Write the container ID to the
///   file" (<https://docs.docker.com/reference/cli/docker/container/create/>).
pub const ARTIFACTS_DIR: &str = "docker-artifacts";
pub const CIDFILE: &str = "cid";

/// A Job id as `arcctl exec` generates it: 32 lowercase hex digits, so it is
/// a safe single path component.
pub fn valid_job_id(id: &str) -> bool {
    id.len() == 32 && id.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// A full engine container id: 64 lowercase hex digits.
pub fn valid_container_id(id: &str) -> bool {
    id.len() == 64 && id.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// The evidence directory of one Job under the ARC data directory (the
/// directory of the database), or `None` for an invalid Job id.
pub fn artifact_dir(data_dir: &std::path::Path, job_id: &str) -> Option<std::path::PathBuf> {
    valid_job_id(job_id).then(|| data_dir.join(ARTIFACTS_DIR).join(job_id))
}

/// At most this many anonymous volumes are listed with one container.
pub const MAX_ANONYMOUS_VOLUMES: usize = 64;
/// The bound of one listed volume name.
pub const MAX_VOLUME_NAME_BYTES: usize = 128;

/// Where a Docker container candidate came from. Absent: the existing
/// Docker sweep rules only (never treated as ARC-created).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CandidateOrigin {
    /// Created by an ARC-tracked Job on a local context, on documented
    /// Docker CLI evidence (SWP-025).
    ArcCreated,
}

/// The container fields of one inventory entry: only a
/// [`RESOURCE_CONTAINER`] entry carries an origin or anonymous volumes, and
/// each volume name is bounded, printable and listed once.
pub fn valid_container_fields(
    resource_type: &str,
    origin: Option<CandidateOrigin>,
    volumes: &[String],
) -> bool {
    let mut seen = std::collections::HashSet::new();
    (origin.is_none() && volumes.is_empty())
        || (resource_type == RESOURCE_CONTAINER
            && volumes.len() <= MAX_ANONYMOUS_VOLUMES
            && volumes.iter().all(|name| {
                !name.is_empty()
                    && name.len() <= MAX_VOLUME_NAME_BYTES
                    && name.bytes().all(|b| b.is_ascii_graphic())
                    && seen.insert(name.as_str())
            }))
}

/// Why `sweeper.docker` is unavailable.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UnavailableReason {
    /// No docker executable configured; the daemon never searches PATH.
    NotConfigured,
    NotFound,
    RemoteContext,
    PermissionDenied,
    Incompatible,
    NotChecked,
}
impl UnavailableReason {
    /// The plain-language reason, identical on the CLI and the desktop.
    pub const fn message(self) -> &'static str {
        match self {
            Self::NotConfigured => {
                "Docker executable not configured: set ARC_DOCKER_PATH for the daemon"
            }
            Self::NotFound => "Docker not found at configured path",
            Self::RemoteContext => "Remote Docker context (ssh/tcp): ARC cleans local engines only",
            Self::PermissionDenied => "Permission denied on Docker socket",
            Self::Incompatible => "Engine not compatible",
            Self::NotChecked => "Docker compatibility not checked yet",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DockerStatus {
    pub available: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<UnavailableReason>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
    /// `sweeper.docker`; effective only while `available`.
    pub switch_enabled: bool,
    /// `sweeper.docker_named_volumes`.
    pub named_volumes_enabled: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_checked_at_ms: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next_check_at_ms: Option<u64>,
}
impl DockerStatus {
    pub fn unavailable(reason: UnavailableReason, switch_enabled: bool, named: bool) -> Self {
        Self {
            available: false,
            reason: Some(reason),
            message: Some(reason.message().into()),
            switch_enabled,
            named_volumes_enabled: named,
            last_checked_at_ms: None,
            next_check_at_ms: None,
        }
    }
    pub fn is_valid(&self) -> bool {
        self.available == self.reason.is_none()
            && self.message.as_deref() == self.reason.map(UnavailableReason::message)
    }
}

pub fn decode_status(value: &Value) -> Result<DockerStatus, &'static str> {
    let status: DockerStatus = decode(value, MAX_RESULT_BYTES)?;
    status
        .is_valid()
        .then_some(status)
        .ok_or(crate::ERROR_INVALID_REQUEST)
}

#[cfg(test)]
mod artifact_tests {
    use super::*;

    #[test]
    fn the_evidence_directory_takes_only_a_generated_job_id() {
        let data = std::path::Path::new("/data");
        let job = "0123456789abcdef0123456789abcdef";
        assert_eq!(
            artifact_dir(data, job),
            Some(data.join("docker-artifacts").join(job))
        );
        for bad in ["../x", "0123456789ABCDEF0123456789ABCDEF", "", "a/b"] {
            assert_eq!(artifact_dir(data, bad), None, "{bad}");
        }
        assert!(valid_container_id(&"a1".repeat(32)));
        assert!(!valid_container_id("web") && !valid_container_id(&"A1".repeat(32)));
    }
}
