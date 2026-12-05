//! Docker engine reads (Lane B): the compatibility check, the scheme-only
//! endpoint classification and the inventory of containers, images and
//! volumes, parsed from the engine's `inspect` JSON. Nothing here deletes.
use super::exec::{self, ExecError, Output};
use arc_detector::{EndpointFact, EndpointKind};
use arc_ipc::sweep::docker::UnavailableReason;
use serde_json::Value;
use std::{collections::BTreeMap, path::Path, time::Duration};

const READ_TIMEOUT: Duration = Duration::from_secs(60);
/// Docker 23.0 (Engine API 1.42) and later: the first engine that labels
/// anonymous volumes `com.docker.volume.anonymous`. On an older engine no
/// volume could be proved anonymous, so SWP-034's anonymous-volume target
/// would silently never apply; such an engine is `Engine not compatible`.
const MIN_API: (u32, u32) = (1, 42);
/// `inspect` arguments per call.
const CHUNK: usize = 100;
const ANONYMOUS_LABEL: &str = "com.docker.volume.anonymous";
pub(crate) const COMPOSE_LABEL: &str = "com.docker.compose.project";

pub(crate) fn args(list: &[&str]) -> Vec<String> {
    list.iter().map(|arg| (*arg).to_owned()).collect()
}

pub(crate) async fn call(executable: &Path, list: &[&str]) -> Result<Output, ExecError> {
    exec::run(executable, args(list), READ_TIMEOUT).await
}

/// Where the current context's engine runs, from its endpoint scheme only
/// (SRS 12.15, DET-011): `unix://` and `npipe://` are local; `ssh://`,
/// `tcp://` and anything else are remote. No address is resolved and no
/// network interface is read.
pub(crate) fn endpoint_is_local(fact: &EndpointFact) -> bool {
    fact.kind == EndpointKind::DockerContext
        && matches!(fact.endpoints.as_slice(), [endpoint]
            if endpoint.starts_with("unix://") || endpoint.starts_with("npipe://"))
}

fn failure(output: &Output) -> UnavailableReason {
    if output.permission_denied() {
        UnavailableReason::PermissionDenied
    } else {
        UnavailableReason::Incompatible
    }
}
fn exec_failure(error: ExecError) -> UnavailableReason {
    match error {
        ExecError::NotFound => UnavailableReason::NotFound,
        ExecError::TimedOut | ExecError::Failed => UnavailableReason::Incompatible,
    }
}

fn api_compatible(version: &Value) -> bool {
    let server = &version["Server"];
    let podman = server["Components"].as_array().is_some_and(|components| {
        components
            .iter()
            .any(|c| c["Name"].as_str().is_some_and(|n| n.contains("Podman")))
    });
    let api = server["ApiVersion"].as_str().and_then(|v| {
        let (major, minor) = v.split_once('.')?;
        Some((major.parse::<u32>().ok()?, minor.parse::<u32>().ok()?))
    });
    !podman && server["Version"].is_string() && api.is_some_and(|api| api >= MIN_API)
}

/// SWP-032: the current context must be local, then `docker version` and
/// `docker system df` must succeed against a compatible engine. A remote
/// engine is never contacted.
pub(crate) async fn compatibility(executable: &Path) -> Result<(), UnavailableReason> {
    let context = call(
        executable,
        &[
            "context",
            "inspect",
            "--format",
            "{{json .Endpoints.docker.Host}}",
        ],
    )
    .await
    .map_err(exec_failure)?;
    if !context.success {
        return Err(failure(&context));
    }
    let host: String = serde_json::from_slice(context.stdout_text().trim().as_bytes())
        .map_err(|_| UnavailableReason::Incompatible)?;
    let fact = EndpointFact {
        kind: EndpointKind::DockerContext,
        selector: "@current".into(),
        endpoints: vec![host],
    };
    if !endpoint_is_local(&fact) {
        return Err(UnavailableReason::RemoteContext);
    }
    let version = call(executable, &["version", "--format", "{{json .}}"])
        .await
        .map_err(exec_failure)?;
    if !version.success {
        return Err(failure(&version));
    }
    let parsed: Value =
        serde_json::from_slice(&version.stdout).map_err(|_| UnavailableReason::Incompatible)?;
    if !api_compatible(&parsed) {
        return Err(UnavailableReason::Incompatible);
    }
    let df = call(executable, &["system", "df", "--format", "{{json .}}"])
        .await
        .map_err(exec_failure)?;
    if !df.success {
        return Err(failure(&df));
    }
    let rows = df.stdout_text();
    let valid = rows
        .lines()
        .filter(|l| !l.trim().is_empty())
        .all(|line| serde_json::from_str::<Value>(line).is_ok_and(|row| row["Type"].is_string()));
    valid.then_some(()).ok_or(UnavailableReason::Incompatible)
}

/// Milliseconds since the epoch of an RFC 3339 time; `None` before 1970
/// (the engine's zero time) or when malformed.
pub(crate) fn rfc3339_ms(text: &str) -> Option<u64> {
    let bytes = text.as_bytes();
    let number = |range: std::ops::Range<usize>| -> Option<i64> {
        let part = text.get(range)?;
        part.bytes()
            .all(|b| b.is_ascii_digit())
            .then(|| part.parse().ok())?
    };
    if bytes.len() < 20 || bytes[4] != b'-' || bytes[7] != b'-' || bytes[13] != b':' {
        return None;
    }
    let (year, month, day) = (number(0..4)?, number(5..7)?, number(8..10)?);
    let (hour, minute, second) = (number(11..13)?, number(14..16)?, number(17..19)?);
    if !matches!(bytes[10], b'T' | b't' | b' ') || !(1..=12).contains(&month) || day < 1 {
        return None;
    }
    let mut rest = &text[19..];
    let mut millis = 0_i64;
    if let Some(fraction) = rest.strip_prefix('.') {
        let digits = fraction.bytes().take_while(u8::is_ascii_digit).count();
        let head = &fraction[..digits.min(3)];
        millis = format!("{head:0<3}").parse().ok()?;
        rest = &fraction[digits..];
    }
    let offset = match rest {
        "Z" | "z" => 0,
        zone if zone.len() == 6 && matches!(zone.as_bytes()[0], b'+' | b'-') => {
            let hours: i64 = zone.get(1..3)?.parse().ok()?;
            let minutes: i64 = zone.get(4..6)?.parse().ok()?;
            let sign = if zone.starts_with('-') { -1 } else { 1 };
            sign * (hours * 60 + minutes) * 60
        }
        _ => return None,
    };
    // Days from the civil date (Howard Hinnant's algorithm).
    let y = if month <= 2 { year - 1 } else { year };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (month + 9) % 12;
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    let seconds = days * 86_400 + hour * 3600 + minute * 60 + second - offset;
    u64::try_from(seconds * 1000 + millis).ok()
}

/// Bytes of a Docker size text such as `512B`, `1.5kB` or `2.1GB` (SI).
pub(crate) fn size_bytes(text: &str) -> Option<u64> {
    let text = text.trim();
    let split = text.find(|c: char| c.is_ascii_alphabetic())?;
    let (number, unit) = text.split_at(split);
    let value: f64 = number.trim().parse().ok()?;
    let scale = match unit.to_ascii_lowercase().as_str() {
        "b" => 1.0,
        "kb" => 1e3,
        "mb" => 1e6,
        "gb" => 1e9,
        "tb" => 1e12,
        _ => return None,
    };
    (value.is_finite() && value >= 0.0).then(|| (value * scale).round() as u64)
}

fn labels(value: &Value) -> BTreeMap<String, String> {
    value
        .as_object()
        .map(|map| {
            map.iter()
                .filter_map(|(k, v)| Some((k.clone(), v.as_str()?.to_owned())))
                .collect()
        })
        .unwrap_or_default()
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Container {
    pub(crate) id: String,
    pub(crate) created: String,
    pub(crate) created_ms: Option<u64>,
    pub(crate) status: String,
    pub(crate) running: bool,
    pub(crate) started_ms: Option<u64>,
    pub(crate) finished_ms: Option<u64>,
    pub(crate) image: String,
    pub(crate) labels: BTreeMap<String, String>,
    pub(crate) volumes: Vec<String>,
    pub(crate) size: Option<u64>,
}
impl Container {
    pub(crate) fn from_json(v: &Value) -> Option<Self> {
        let created = v["Created"].as_str()?.to_owned();
        Some(Self {
            id: v["Id"].as_str()?.to_owned(),
            created_ms: rfc3339_ms(&created),
            created,
            status: v["State"]["Status"].as_str()?.to_owned(),
            running: v["State"]["Running"].as_bool().unwrap_or(false),
            started_ms: v["State"]["StartedAt"].as_str().and_then(rfc3339_ms),
            finished_ms: v["State"]["FinishedAt"].as_str().and_then(rfc3339_ms),
            image: v["Image"].as_str()?.to_owned(),
            labels: labels(&v["Config"]["Labels"]),
            volumes: v["Mounts"]
                .as_array()
                .map(|mounts| {
                    mounts
                        .iter()
                        .filter(|m| m["Type"] == "volume")
                        .filter_map(|m| m["Name"].as_str().map(str::to_owned))
                        .collect()
                })
                .unwrap_or_default(),
            size: v["SizeRw"].as_u64(),
        })
    }
    /// The latest time the engine records for this container.
    pub(crate) fn last_ms(&self) -> Option<u64> {
        [self.created_ms, self.started_ms, self.finished_ms]
            .into_iter()
            .flatten()
            .max()
    }
    pub(crate) fn project(&self) -> Option<&str> {
        self.labels.get(COMPOSE_LABEL).map(String::as_str)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Image {
    pub(crate) id: String,
    pub(crate) tags: Vec<String>,
    pub(crate) created: String,
    pub(crate) created_ms: Option<u64>,
    /// The engine's `Metadata.LastTagTime`: a `docker build -t` of an
    /// already built image moves it without changing the image.
    pub(crate) tagged_ms: Option<u64>,
    pub(crate) size: Option<u64>,
    pub(crate) labels: BTreeMap<String, String>,
}
impl Image {
    pub(crate) fn from_json(v: &Value) -> Option<Self> {
        let created = v["Created"].as_str()?.to_owned();
        Some(Self {
            id: v["Id"].as_str()?.to_owned(),
            tags: v["RepoTags"]
                .as_array()
                .map(|tags| {
                    tags.iter()
                        .filter_map(Value::as_str)
                        .filter(|t| *t != "<none>:<none>")
                        .map(str::to_owned)
                        .collect()
                })
                .unwrap_or_default(),
            created_ms: rfc3339_ms(&created),
            tagged_ms: v["Metadata"]["LastTagTime"].as_str().and_then(rfc3339_ms),
            created,
            size: v["Size"].as_u64(),
            labels: labels(&v["Config"]["Labels"]),
        })
    }
    pub(crate) fn dangling(&self) -> bool {
        self.tags.is_empty()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Volume {
    pub(crate) name: String,
    pub(crate) created: String,
    pub(crate) created_ms: Option<u64>,
    pub(crate) labels: BTreeMap<String, String>,
    pub(crate) size: Option<u64>,
}
impl Volume {
    pub(crate) fn from_json(v: &Value) -> Option<Self> {
        let created = v["CreatedAt"].as_str()?.to_owned();
        Some(Self {
            name: v["Name"].as_str()?.to_owned(),
            created_ms: rfc3339_ms(&created),
            created,
            labels: labels(&v["Labels"]),
            size: None,
        })
    }
    /// Anonymous only on the engine's positive evidence, its
    /// `com.docker.volume.anonymous` label. A 64-hex name alone proves
    /// nothing (`docker volume create <hex>` is a named volume), so an
    /// unlabelled volume is treated as named and waits for its switch.
    pub(crate) fn anonymous(&self) -> bool {
        self.labels.contains_key(ANONYMOUS_LABEL)
    }
    /// The ledger identity: a re-created volume of the same name differs.
    pub(crate) fn identity(&self) -> String {
        format!("{}@{}", self.name, self.created)
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Inventory {
    pub(crate) containers: Vec<Container>,
    pub(crate) images: Vec<Image>,
    pub(crate) volumes: Vec<Volume>,
    /// Image reference → end of the latest ARC Job window in which the
    /// engine created a container from it (`job_events`, SWP-035).
    pub(crate) run_uses: BTreeMap<String, u64>,
}

fn names(output: &Output) -> Vec<String> {
    let mut list: Vec<String> = output
        .stdout_text()
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(str::to_owned)
        .collect();
    list.sort();
    list.dedup();
    list
}

/// `inspect` the named objects in chunks. An object removed meanwhile is
/// skipped; any other failure fails the read.
pub(crate) async fn inspect(
    executable: &Path,
    prefix: &[&str],
    names: &[String],
) -> Result<Vec<Value>, ExecError> {
    let mut found = Vec::new();
    for chunk in names.chunks(CHUNK) {
        let mut list = args(prefix);
        list.extend(chunk.iter().cloned());
        let output = exec::run(executable, list, READ_TIMEOUT).await?;
        if !output.success && !output.no_such_object() {
            return Err(ExecError::Failed);
        }
        let parsed: Value = serde_json::from_slice(&output.stdout).unwrap_or(Value::Null);
        match parsed {
            Value::Array(items) => found.extend(items),
            _ if output.success => return Err(ExecError::Failed),
            _ => {}
        }
    }
    Ok(found)
}

pub(crate) async fn containers(executable: &Path) -> Result<Vec<Container>, ExecError> {
    let ids = call(
        executable,
        &["container", "ls", "--all", "--quiet", "--no-trunc"],
    )
    .await?;
    if !ids.success {
        return Err(ExecError::Failed);
    }
    let items = inspect(
        executable,
        &["container", "inspect", "--size"],
        &names(&ids),
    )
    .await?;
    items
        .iter()
        .map(|v| Container::from_json(v).ok_or(ExecError::Failed))
        .collect()
}

/// The whole inventory, read before any decision.
pub(crate) async fn read(executable: &Path) -> Result<Inventory, ExecError> {
    let containers = containers(executable).await?;
    let ids = call(executable, &["image", "ls", "--quiet", "--no-trunc"]).await?;
    if !ids.success {
        return Err(ExecError::Failed);
    }
    let images = inspect(executable, &["image", "inspect"], &names(&ids))
        .await?
        .iter()
        .map(|v| Image::from_json(v).ok_or(ExecError::Failed))
        .collect::<Result<Vec<_>, _>>()?;
    let list = call(executable, &["volume", "ls", "--quiet"]).await?;
    if !list.success {
        return Err(ExecError::Failed);
    }
    let mut volumes = inspect(executable, &["volume", "inspect"], &names(&list))
        .await?
        .iter()
        .map(|v| Volume::from_json(v).ok_or(ExecError::Failed))
        .collect::<Result<Vec<_>, _>>()?;
    if !volumes.is_empty() {
        let sizes = volume_sizes(executable).await;
        for volume in &mut volumes {
            volume.size = sizes.get(&volume.name).copied();
        }
    }
    Ok(Inventory {
        containers,
        images,
        volumes,
        run_uses: BTreeMap::new(),
    })
}

/// Volume sizes from `docker system df --verbose`; empty when unreadable.
pub(crate) async fn volume_sizes(executable: &Path) -> BTreeMap<String, u64> {
    let Ok(output) = call(
        executable,
        &["system", "df", "--verbose", "--format", "{{json .}}"],
    )
    .await
    else {
        return BTreeMap::new();
    };
    let parsed: Value = serde_json::from_slice(&output.stdout).unwrap_or(Value::Null);
    parsed["Volumes"]
        .as_array()
        .map(|volumes| {
            volumes
                .iter()
                .filter_map(|v| {
                    Some((
                        v["Name"].as_str()?.to_owned(),
                        size_bytes(v["Size"].as_str()?)?,
                    ))
                })
                .collect()
        })
        .unwrap_or_default()
}
