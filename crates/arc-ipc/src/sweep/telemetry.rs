//! Lane C wire types: Anonymous Usage Statistics (SRS 17.5, ADR-017).
//!
//! Events follow the Aptabase event model: an event name plus aggregate
//! properties, posted by the daemon as a JSON array of [`WireEvent`] to
//! `<endpoint>/api/v0/events` (aptabase-swift `Event.swift` and
//! `EventDispatcher.swift`). Every property is a closed enum, a bounded
//! count or a validated version/id string, so no path, file name, argv,
//! project name, user name, PID, chat text, environment variable or IP
//! address can be represented: the types enforce SRS 17.5's allowed list.
use super::{decode, docker::UnavailableReason, SweepKind, MAX_RESULT_BYTES};
use crate::governor::GovernorSwitchKey;
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;

/// The version of the event set below.
pub const EVENT_SET_VERSION: u32 = 1;
pub const EVENT_APP_STARTED: &str = "app_started";
pub const EVENT_SWITCH_CHANGED: &str = "switch_changed";
pub const EVENT_SWEEP_COMPLETED: &str = "sweep_completed";
pub const EVENT_SWEEP_UNAVAILABLE: &str = "sweep_unavailable";
pub const EVENTS: [&str; 4] = [
    EVENT_APP_STARTED,
    EVENT_SWITCH_CHANGED,
    EVENT_SWEEP_COMPLETED,
    EVENT_SWEEP_UNAVAILABLE,
];
/// Fixed, versioned reclaimed-size ranges (never an exact size).
pub const SIZE_RANGES: [&str; 4] = ["<100MB", "100MB-1GB", "1-10GB", ">10GB"];
/// The Aptabase batch path below the configured endpoint.
pub const EVENTS_PATH: &str = "/api/v0/events";
/// Aptabase accepts at most 25 events per batch.
pub const MAX_BATCH: usize = 25;

/// SRS 17.5: the only collected items, listed on the first-run screen.
pub const COLLECTED_ITEMS: [&str; 7] = [
    "App and daemon version",
    "OS type and architecture",
    "Switch states",
    "Sweep counts and reclaimed size (ranges)",
    "Command classification counts",
    "Error codes",
    "A random install ID that resets when you reinstall",
];
/// SRS 17.5: never collected.
pub const NEVER_COLLECTED: [&str; 9] = [
    "paths",
    "file names",
    "argv",
    "project names",
    "user names",
    "PIDs",
    "chat text",
    "environment variables",
    "IP addresses",
];

/// The fixed range of a reclaimed size.
pub const fn size_range(bytes: u64) -> &'static str {
    SizeRange::of(bytes).as_str()
}

/// A reclaimed size, only ever as one of [`SIZE_RANGES`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SizeRange {
    #[serde(rename = "<100MB")]
    Under100Mb,
    #[serde(rename = "100MB-1GB")]
    Under1Gb,
    #[serde(rename = "1-10GB")]
    Under10Gb,
    #[serde(rename = ">10GB")]
    Over10Gb,
}
impl SizeRange {
    pub const fn of(bytes: u64) -> Self {
        const MB: u64 = 1_000_000;
        if bytes < 100 * MB {
            Self::Under100Mb
        } else if bytes < 1_000 * MB {
            Self::Under1Gb
        } else if bytes < 10_000 * MB {
            Self::Under10Gb
        } else {
            Self::Over10Gb
        }
    }
    pub const fn as_str(self) -> &'static str {
        SIZE_RANGES[self as usize]
    }
}

/// The OS type (never its version or host name).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OsKind {
    Macos,
    Windows,
    Linux,
    Other,
}
impl OsKind {
    pub const fn current() -> Self {
        if cfg!(target_os = "macos") {
            Self::Macos
        } else if cfg!(windows) {
            Self::Windows
        } else if cfg!(target_os = "linux") {
            Self::Linux
        } else {
            Self::Other
        }
    }
    /// The Aptabase `systemProps.osName`.
    pub const fn display(self) -> &'static str {
        match self {
            Self::Macos => "macOS",
            Self::Windows => "Windows",
            Self::Linux => "Linux",
            Self::Other => "Other",
        }
    }
    pub fn from_display(value: &str) -> Option<Self> {
        [Self::Macos, Self::Windows, Self::Linux, Self::Other]
            .into_iter()
            .find(|os| os.display() == value)
    }
}

/// The CPU architecture.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Arch {
    Aarch64,
    X86_64,
    Other,
}
impl Arch {
    pub const fn current() -> Self {
        if cfg!(target_arch = "aarch64") {
            Self::Aarch64
        } else if cfg!(target_arch = "x86_64") {
            Self::X86_64
        } else {
            Self::Other
        }
    }
}

/// Generates a newtype over `String` whose deserialization validates.
macro_rules! checked_string {
    ($(#[$doc:meta])* $name:ident, $check:expr) => {
        $(#[$doc])*
        #[derive(Debug, Clone, PartialEq, Eq, Serialize)]
        #[serde(transparent)]
        pub struct $name(String);
        impl $name {
            pub fn parse(value: &str) -> Option<Self> {
                let check: fn(&str) -> bool = $check;
                check(value).then(|| Self(value.to_owned()))
            }
            pub fn as_str(&self) -> &str {
                &self.0
            }
        }
        impl<'de> Deserialize<'de> for $name {
            fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
                let value = String::deserialize(deserializer)?;
                Self::parse(&value).ok_or_else(|| serde::de::Error::custom("invalid value"))
            }
        }
    };
}
checked_string!(
    /// A release version: one to four dot-separated numbers, e.g. `0.1.0`.
    Version,
    |value| {
        let parts: Vec<&str> = value.split('.').collect();
        (1..=4).contains(&parts.len())
            && parts
                .iter()
                .all(|part| (1..=5).contains(&part.len()) && part.bytes().all(|b| b.is_ascii_digit()))
    }
);
checked_string!(
    /// The random install id: 32 lowercase hex digits, persisted by the
    /// daemon and new after a reinstall (a fresh database).
    InstallId,
    |value| value.len() == 32 && value.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
);

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AppStarted {
    pub daemon_version: Version,
    pub os: OsKind,
    pub arch: Arch,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SwitchChanged {
    pub key: GovernorSwitchKey,
    pub enabled: bool,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SweepCompleted {
    pub kind: SweepKind,
    pub count: u32,
    pub reclaimed: SizeRange,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SweepUnavailable {
    pub kind: SweepKind,
    pub code: UnavailableReason,
}

/// One event of the versioned set ([`EVENTS`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TelemetryEvent {
    AppStarted(AppStarted),
    SwitchChanged(SwitchChanged),
    SweepCompleted(SweepCompleted),
    SweepUnavailable(SweepUnavailable),
}
impl TelemetryEvent {
    /// `app_started` for this build.
    pub fn app_started(daemon_version: &str) -> Option<Self> {
        Some(Self::AppStarted(AppStarted {
            daemon_version: Version::parse(daemon_version)?,
            os: OsKind::current(),
            arch: Arch::current(),
        }))
    }
    /// `sweep_completed`; the size is reduced to its fixed range.
    pub fn sweep_completed(kind: SweepKind, count: u32, reclaimed_bytes: u64) -> Self {
        Self::SweepCompleted(SweepCompleted {
            kind,
            count,
            reclaimed: SizeRange::of(reclaimed_bytes),
        })
    }
    pub const fn name(&self) -> &'static str {
        match self {
            Self::AppStarted(_) => EVENT_APP_STARTED,
            Self::SwitchChanged(_) => EVENT_SWITCH_CHANGED,
            Self::SweepCompleted(_) => EVENT_SWEEP_COMPLETED,
            Self::SweepUnavailable(_) => EVENT_SWEEP_UNAVAILABLE,
        }
    }
    /// The aggregate properties object.
    pub fn props(&self) -> Value {
        let value = match self {
            Self::AppStarted(props) => serde_json::to_value(props),
            Self::SwitchChanged(props) => serde_json::to_value(props),
            Self::SweepCompleted(props) => serde_json::to_value(props),
            Self::SweepUnavailable(props) => serde_json::to_value(props),
        };
        value.unwrap_or(Value::Null)
    }
    /// Only a name of the set with exactly its typed properties decodes.
    pub fn decode(name: &str, props: &Value) -> Option<Self> {
        let props = props.clone();
        Some(match name {
            EVENT_APP_STARTED => Self::AppStarted(serde_json::from_value(props).ok()?),
            EVENT_SWITCH_CHANGED => Self::SwitchChanged(serde_json::from_value(props).ok()?),
            EVENT_SWEEP_COMPLETED => Self::SweepCompleted(serde_json::from_value(props).ok()?),
            EVENT_SWEEP_UNAVAILABLE => Self::SweepUnavailable(serde_json::from_value(props).ok()?),
            _ => return None,
        })
    }
}

/// Aptabase `systemProps`. Locale, OS version and device model are always
/// empty: SRS 17.5 allows only the OS type and versions.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SystemProps {
    pub is_debug: bool,
    pub locale: Empty,
    pub os_name: OsName,
    pub os_version: Empty,
    pub app_version: Version,
    pub app_build_number: Empty,
    pub sdk_version: SdkVersion,
    pub device_model: Empty,
}
checked_string!(
    /// Always the empty string.
    Empty,
    str::is_empty
);
checked_string!(
    /// An [`OsKind::display`] name.
    OsName,
    |value| OsKind::from_display(value).is_some()
);
checked_string!(
    /// `arc-daemon@<version>`.
    SdkVersion,
    |value| value
        .strip_prefix("arc-daemon@")
        .is_some_and(|version| Version::parse(version).is_some())
);
impl SystemProps {
    pub fn new(app_version: Version) -> Self {
        let empty = || Empty(String::new());
        Self {
            is_debug: false,
            locale: empty(),
            os_name: OsName(OsKind::current().display().to_owned()),
            os_version: empty(),
            sdk_version: SdkVersion(format!("arc-daemon@{}", app_version.as_str())),
            app_version,
            app_build_number: empty(),
            device_model: empty(),
        }
    }
}

/// One element of the posted JSON array (the Aptabase event model).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct WireEvent {
    /// UTC `YYYY-MM-DDTHH:MM:SS.mmmZ` of the event's creation.
    pub timestamp: Timestamp,
    /// The random install id.
    pub session_id: InstallId,
    pub event_name: String,
    pub system_props: SystemProps,
    pub props: Value,
}
checked_string!(
    /// A UTC timestamp `YYYY-MM-DDTHH:MM:SS.mmmZ`.
    Timestamp,
    |value| {
        let bytes = value.as_bytes();
        bytes.len() == 24
            && bytes.iter().enumerate().all(|(i, b)| match i {
                4 | 7 => *b == b'-',
                10 => *b == b'T',
                13 | 16 => *b == b':',
                19 => *b == b'.',
                23 => *b == b'Z',
                _ => b.is_ascii_digit(),
            })
    }
);
impl Timestamp {
    /// Format Unix milliseconds (proleptic Gregorian, UTC).
    pub fn from_unix_ms(ms: u64) -> Self {
        let (days, rest) = (ms / 86_400_000, ms % 86_400_000);
        // Howard Hinnant's civil_from_days.
        let z = days as i64 + 719_468;
        let era = z.div_euclid(146_097);
        let doe = z.rem_euclid(146_097);
        let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let day = doy - (153 * mp + 2) / 5 + 1;
        let month = if mp < 10 { mp + 3 } else { mp - 9 };
        let year = yoe + era * 400 + i64::from(month <= 2);
        Self(format!(
            "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}.{:03}Z",
            rest / 3_600_000,
            rest / 60_000 % 60,
            rest / 1_000 % 60,
            rest % 1_000
        ))
    }
}
impl WireEvent {
    pub fn new(event: &TelemetryEvent, at_ms: u64, install: &InstallId, app: &Version) -> Self {
        Self {
            timestamp: Timestamp::from_unix_ms(at_ms),
            session_id: install.clone(),
            event_name: event.name().to_owned(),
            system_props: SystemProps::new(app.clone()),
            props: event.props(),
        }
    }
    /// The typed event, when the name and properties belong to the set.
    pub fn event(&self) -> Option<TelemetryEvent> {
        TelemetryEvent::decode(&self.event_name, &self.props)
    }
}

/// Decode a posted body: every element must be a [`WireEvent`] of the set.
pub fn decode_batch(body: &[u8]) -> Result<Vec<(WireEvent, TelemetryEvent)>, &'static str> {
    let events: Vec<WireEvent> = serde_json::from_slice(body).map_err(|_| "invalid batch")?;
    if events.is_empty() || events.len() > MAX_BATCH {
        return Err("invalid batch size");
    }
    events
        .into_iter()
        .map(|wire| {
            let event = wire.event().ok_or("event outside the versioned set")?;
            Ok((wire, event))
        })
        .collect()
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TelemetryStatus {
    /// `telemetry.enabled`.
    pub enabled: bool,
    /// An endpoint and its CA file are configured; nothing is sent otherwise.
    pub endpoint_configured: bool,
    pub queued_events: u64,
    /// Delivery counters. Only a daemon started with the test seam
    /// `ARC_TELEMETRY_DIAGNOSTICS` reports them; a production status never
    /// carries the field, so the desktop contract is unchanged.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub diagnostics: Option<DeliveryDiagnostics>,
}

/// What the delivery path did since the daemon started (observable proof
/// that a delivery opportunity occurred, for tests that assert a negative).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DeliveryDiagnostics {
    /// Cadence delivery attempts that finished, whatever their outcome.
    pub attempts: u64,
    /// Connections started to the endpoint.
    pub connects: u64,
    /// Events the endpoint accepted.
    pub sent_events: u64,
    /// Staged sends dropped before any request byte was written.
    pub cancelled: u64,
}

pub fn decode_status(value: &Value) -> Result<TelemetryStatus, &'static str> {
    decode(value, MAX_RESULT_BYTES)
}

#[cfg(test)]
#[path = "telemetry/tests.rs"]
mod tests;
