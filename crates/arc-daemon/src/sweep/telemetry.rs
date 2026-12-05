//! Lane C: Anonymous Usage Statistics (SRS 17.5, ADR-017).
//!
//! The daemon alone holds the offline queue (`arc_storage::telemetry_queue`)
//! and alone sends; the WebView never does. Events are the versioned,
//! typed set of `arc_ipc::sweep::telemetry` (the Aptabase event model).
//!
//! - `app_started` is queued on the first cadence tick after start;
//!   `switch_changed` in every committed switch transaction; other
//!   producers call `arc_storage::telemetry_queue::record`. Nothing is
//!   queued while `telemetry.enabled` is OFF, and OFF discards the queue.
//! - Delivery runs on the existing retention cadence (no timer): batches of
//!   the oldest events are posted over TLS (rustls with ring, via
//!   tokio-rustls) to `ARC_TELEMETRY_ENDPOINT`, trusting only the CA file
//!   `ARC_TELEMETRY_CA_FILE` (`ARC_TELEMETRY_APP_KEY` is sent as the
//!   Aptabase `App-Key` when set). Without both an endpoint and a CA file
//!   no socket is opened and events stay queued under the fixed row cap.
//!   A failed post keeps the batch for a later tick.
//! - Sweep passes record one `sweep_completed` / `sweep_unavailable` event
//!   each through [`record_outcome`] and [`record_unavailable`] (`produce`).
//! - OFF stops a staged send before its first byte (`stage`): the committed
//!   OFF calls [`switched_off`], and the post checks it before it connects
//!   and right before it writes.
mod https;
mod produce;
mod stage;

pub(crate) use produce::{record_outcome, record_unavailable};
#[cfg(test)]
pub(crate) use stage::connects_started;
pub(crate) use stage::switched_off;

use super::{db, maintenance};
use crate::db_worker::DbClient;
use arc_ipc::{
    governor::GovernorSwitchKey as Key,
    sweep::telemetry::{TelemetryEvent, TelemetryStatus, Version, WireEvent, MAX_BATCH},
};
use arc_storage::telemetry_queue as queue;
use stage::Stage;
use std::{
    path::PathBuf,
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};

pub(crate) const ENDPOINT_ENV: &str = "ARC_TELEMETRY_ENDPOINT";
pub(crate) const CA_FILE_ENV: &str = "ARC_TELEMETRY_CA_FILE";
pub(crate) const APP_KEY_ENV: &str = "ARC_TELEMETRY_APP_KEY";
const DAEMON_VERSION: &str = env!("CARGO_PKG_VERSION");
/// One attempt drains at most the whole capped queue.
const MAX_BATCHES: usize = queue::MAX_QUEUED_EVENTS.div_ceil(MAX_BATCH);
const ATTEMPT_DEADLINE: Duration = Duration::from_secs(30);

/// At most one cadence delivery runs at a time.
static DELIVERING: AtomicBool = AtomicBool::new(false);

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Config {
    pub(crate) endpoint: Option<String>,
    pub(crate) ca_file: Option<PathBuf>,
    pub(crate) app_key: Option<String>,
}
/// Contract constructors (wave 1): lanes may change the fields, never these
/// signatures, so the contract tests build configurations only through them.
impl Config {
    /// No configured endpoint and no CA file.
    #[cfg(test)]
    pub(crate) fn none() -> Self {
        Self::from_parts(None, None)
    }
    pub(crate) fn from_parts(endpoint: Option<String>, ca_file: Option<PathBuf>) -> Self {
        Self {
            endpoint,
            ca_file,
            app_key: None,
        }
    }
    pub(crate) fn from_env() -> Self {
        let value = |name| std::env::var_os(name).filter(|value| !value.is_empty());
        let mut config = Self::from_parts(
            value(ENDPOINT_ENV).and_then(|value| value.into_string().ok()),
            value(CA_FILE_ENV).map(PathBuf::from),
        );
        config.app_key = value(APP_KEY_ENV)
            .and_then(|value| value.into_string().ok())
            .filter(|key| key.len() <= 128 && key.bytes().all(|b| b.is_ascii_graphic()));
        config
    }
    /// Both an endpoint and its CA file: the only state that may send.
    pub(crate) fn deliverable(&self) -> bool {
        self.endpoint.is_some() && self.ca_file.is_some()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Delivery {
    /// No endpoint or no CA file: nothing was opened or sent.
    NotConfigured,
    /// `telemetry.enabled` is OFF.
    Disabled,
    /// Events accepted by the endpoint in this attempt.
    Sent(u64),
}

/// One delivery attempt of the queued events, oldest first.
pub(crate) async fn deliver(
    client: &DbClient,
    config: &Config,
    deadline: Instant,
) -> Result<Delivery, &'static str> {
    let Some(url) = &config.endpoint else {
        return Ok(Delivery::NotConfigured);
    };
    let app = Version::parse(DAEMON_VERSION).ok_or(https::ERROR_ENDPOINT)?;
    let mut sent = 0;
    for _ in 0..MAX_BATCHES {
        // Opened before the read: an OFF committed after it cancels the send.
        let stage = Stage::open();
        let batch = db(client, deadline, |connection| {
            if !arc_storage::sweep_switch::enabled(connection, Key::TelemetryEnabled)? {
                return Ok(None);
            }
            let now = crate::db_worker::jobs::now();
            Ok::<_, arc_storage::jobs::JobError>(Some((
                queue::install_id(connection, now)?,
                queue::oldest(connection, MAX_BATCH)?,
            )))
        })
        .await?
        .map_err(|error| error.code())?;
        let Some((install, rows)) = batch else {
            return Ok(if sent == 0 {
                Delivery::Disabled
            } else {
                Delivery::Sent(sent)
            });
        };
        let Some(ca_file) = &config.ca_file else {
            return Ok(Delivery::NotConfigured);
        };
        let endpoint = https::Endpoint::parse(url).ok_or(https::ERROR_ENDPOINT)?;
        if rows.is_empty() {
            break;
        }
        // A stored row outside the versioned set is dropped unsent.
        let events: Vec<WireEvent> = rows
            .iter()
            .filter_map(|row| {
                let event = queue::event_of(row)?;
                Some(WireEvent::new(&event, row.created_at_ms, &install, &app))
            })
            .collect();
        if !events.is_empty() {
            let body = serde_json::to_vec(&events).map_err(|_| https::ERROR_SEND)?;
            let posted = https::post(
                &endpoint,
                ca_file,
                config.app_key.as_deref(),
                &body,
                stage,
                deadline,
            )
            .await;
            if posted == Err(https::ERROR_CANCELLED) {
                stage::cancelled();
            }
            posted?;
            stage::sent(events.len() as u64);
            sent += events.len() as u64;
        }
        if !stage.live() {
            // An OFF discarded the queue meanwhile; these ids may be reused.
            return Ok(Delivery::Sent(sent));
        }
        let ids: Vec<i64> = rows.iter().map(|row| row.id).collect();
        db(client, deadline, move |connection| {
            queue::remove(connection, &ids)
        })
        .await?
        .map_err(|error| error.code())?;
    }
    Ok(Delivery::Sent(sent))
}

/// After every committed switch change, before it is acknowledged: a
/// `telemetry.enabled` that is OFF cancels every staged send.
pub(crate) fn after_switch_commit(connection: &rusqlite::Connection) {
    if arc_storage::sweep_switch::enabled(connection, Key::TelemetryEnabled) == Ok(false) {
        switched_off();
    }
}

/// `telemetry.status`.
pub(crate) async fn status(
    client: &DbClient,
    deadline: Instant,
) -> Result<TelemetryStatus, &'static str> {
    let endpoint_configured = Config::from_env().deliverable();
    db(client, deadline, move |connection| {
        Ok::<_, arc_storage::jobs::JobError>(TelemetryStatus {
            enabled: arc_storage::sweep_switch::enabled(connection, Key::TelemetryEnabled)?,
            endpoint_configured,
            queued_events: queue::len(connection)?,
            diagnostics: stage::diagnostics(),
        })
    })
    .await?
    .map_err(|error| error.code())
}

/// One retention tick: queue `app_started` once per daemon start, then
/// deliver in the background when an endpoint is configured.
pub(crate) async fn cadence(client: &DbClient, first: bool) {
    if first {
        if let Some(event) = TelemetryEvent::app_started(DAEMON_VERSION) {
            let _ = maintenance(client, Instant::now() + ATTEMPT_DEADLINE, move |c| {
                queue::record(c, &event, crate::db_worker::jobs::now())
            })
            .await;
        }
    }
    let config = Config::from_env();
    if config.endpoint.is_none() || DELIVERING.swap(true, Ordering::AcqRel) {
        return;
    }
    let client = client.clone();
    tokio::spawn(async move {
        let _ = deliver(&client, &config, Instant::now() + ATTEMPT_DEADLINE).await;
        stage::attempt_finished();
        DELIVERING.store(false, Ordering::Release);
    });
}
