//! Phase 4 typed reads (contract, wave 1): `policy.learning_stats` (Lane A),
//! `policy.adaptive_windows` (Lane B) and `meter.trend` (Lane C). Phase 4
//! learning-and-foreground: the `policy.rollback` compare-and-set (Lane B,
//! one IMMEDIATE transaction that commits), `meter.jobs_per_core_hour` and
//! `meter.learning_effect` (Lane C). Phase 4 traffic polish:
//! `meter.pressure_alerts` (`arc_storage::pressure_alerts::read`). Switch
//! catalogue: `sweep.cleanup_summary` (`arc_storage::cleanup_summary::read`)
//! and `meter.measurement` (the committed `meter.enabled` switch).
//! A daemon without them answers
//! `UNSUPPORTED_CAPABILITY`.
//!
//! Called from `policy_dispatch::dispatch` on the authenticated connection;
//! each read runs on the single SQLite writer as `Input::Learning` through
//! `db_worker::policy` in one read transaction, and the lane's storage read
//! (`arc_storage::{learning_stats, adaptive_windows, rollup_trend}::read`)
//! builds the reply. This file only decodes and routes.
use super::{write, Handler, Input, RuntimeLimits, Value};
use crate::runtime_metrics::RuntimeMetrics;
use arc_ipc::{
    learning::{self, rollback},
    meter::{core_hours, learning_effect, measurement, pressure_alerts, trend},
    sweep::cleanup_summary,
    Request, Response, PROTOCOL_VERSION,
};
use std::{sync::Arc, time::Instant};
use tokio::net::UnixStream;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Query {
    LearningStats,
    AdaptiveWindows,
    Trend(trend::TrendQuery),
    Rollback(rollback::RollbackRequest),
    CoreHours(core_hours::CoreHoursQuery),
    LearningEffect,
    PressureAlerts,
    /// Switch catalogue: `sweep.cleanup_summary` (`notifications.cleanup`).
    CleanupSummary,
    /// Switch catalogue: `meter.measurement` (`meter.enabled`).
    MeterMeasurement,
}

fn classify(request: &Request) -> Option<Result<Query, &'static str>> {
    if request.protocol_version != PROTOCOL_VERSION {
        return None;
    }
    Some(match request.operation.as_str() {
        learning::OPERATION_LEARNING_STATS => {
            learning::decode_request(&request.payload).map(|()| Query::LearningStats)
        }
        learning::OPERATION_ADAPTIVE_WINDOWS => {
            learning::decode_request(&request.payload).map(|()| Query::AdaptiveWindows)
        }
        trend::OPERATION_METER_TREND => trend::decode_query(&request.payload).map(Query::Trend),
        rollback::OPERATION_POLICY_ROLLBACK => {
            rollback::decode_request(&request.payload).map(Query::Rollback)
        }
        core_hours::OPERATION_JOBS_PER_CORE_HOUR => {
            core_hours::decode_query(&request.payload).map(Query::CoreHours)
        }
        learning_effect::OPERATION_LEARNING_EFFECT => {
            learning_effect::decode_request(&request.payload).map(|()| Query::LearningEffect)
        }
        pressure_alerts::OPERATION_PRESSURE_ALERTS => {
            pressure_alerts::decode_request(&request.payload).map(|()| Query::PressureAlerts)
        }
        cleanup_summary::OPERATION_CLEANUP_SUMMARY => {
            cleanup_summary::decode_request(&request.payload).map(|()| Query::CleanupSummary)
        }
        measurement::OPERATION_METER_MEASUREMENT => {
            measurement::decode_request(&request.payload).map(|()| Query::MeterMeasurement)
        }
        _ => return None,
    })
}

pub(super) async fn dispatch(
    stream: &UnixStream,
    request: &Request,
    limits: &RuntimeLimits,
    handler: Option<&Handler>,
    metrics: &Arc<RuntimeMetrics>,
) -> bool {
    let Some(query) = classify(request) else {
        return false;
    };
    let deadline = Instant::now() + limits.db_response_timeout;
    let error = |code| Response::error(&request.request_id, code);
    let Some(handler) = handler else {
        let response = error(arc_ipc::ERROR_UNSUPPORTED_CAPABILITY);
        write(stream, &response, deadline, metrics).await;
        return true;
    };
    let work_end = deadline
        - limits
            .write_timeout
            .min(deadline.saturating_duration_since(Instant::now()) / 2);
    let response = match (query, crate::platform::peer_pid(stream)) {
        (Err(code), _) => error(code),
        (_, Err(_)) => error(arc_ipc::ERROR_INVALID_REQUEST),
        (Ok(query), Ok(peer)) => match tokio::time::timeout_at(
            tokio::time::Instant::from_std(work_end),
            handler(Input::Learning(query), peer, work_end),
        )
        .await
        .unwrap_or(Err(arc_ipc::ERROR_DB_BUSY))
        {
            Ok(Value::Read(value)) => Response::ok(&request.request_id, value),
            Err(code) => error(code),
            Ok(_) => error(arc_ipc::ERROR_DB_BUSY),
        },
    };
    write(stream, &response, deadline, metrics).await;
    true
}

/// The bounded read on the writer; the reply value is sent unchanged.
pub(crate) fn read(
    connection: &mut rusqlite::Connection,
    query: Query,
    policy: &arc_traffic::Policy,
    now_ms: u64,
) -> Result<serde_json::Value, arc_storage::jobs::JobError> {
    use arc_storage::{
        adaptive_windows, jobs::JobError, learning, learning_stats, meter_core_hours, rollup_trend,
    };
    let json = |value: Result<serde_json::Value, _>| value.map_err(|_| JobError::StorageFailure);
    if let Query::Rollback(request) = query {
        let tx = connection.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        let value = json(serde_json::to_value(learning::versions::rollback(
            &tx, &request, now_ms,
        )?))?;
        tx.commit()?;
        return Ok(value);
    }
    let tx = connection.transaction()?;
    let value = match query {
        Query::LearningStats => {
            let gate = learning::gate(&tx)?;
            json(serde_json::to_value(learning_stats::read(
                &tx, gate, now_ms,
            )?))
        }
        Query::AdaptiveWindows => {
            let gate = learning::gate(&tx)?;
            json(serde_json::to_value(adaptive_windows::read(
                &tx, gate, policy, now_ms,
            )?))
        }
        Query::Trend(query) => json(serde_json::to_value(rollup_trend::read(&tx, &query)?)),
        Query::CoreHours(query) => json(serde_json::to_value(meter_core_hours::read(&tx, &query)?)),
        Query::LearningEffect => json(serde_json::to_value(learning_effect::LearningEffect {
            schema_version: learning_effect::SCHEMA_VERSION,
            before_after: learning::effect::read(&tx, now_ms)?,
            savings_estimate: learning::estimate::read(&tx, now_ms)?,
        })),
        Query::PressureAlerts => json(serde_json::to_value(arc_storage::pressure_alerts::read(
            &tx,
        )?)),
        Query::CleanupSummary => json(serde_json::to_value(arc_storage::cleanup_summary::read(
            &tx,
        )?)),
        Query::MeterMeasurement => {
            let switch = learning::state(&tx, arc_ipc::governor::GovernorSwitchKey::MeterEnabled)?;
            json(serde_json::to_value(
                measurement::MeterMeasurement::of_switch(switch.enabled, switch.updated_at_ms),
            ))
        }
        Query::Rollback(_) => unreachable!("committed above"),
    }?;
    drop(tx);
    let limit = match query {
        Query::Trend(_) => trend::MAX_TREND_BYTES,
        Query::LearningEffect => learning_effect::MAX_EFFECT_BYTES,
        Query::PressureAlerts => pressure_alerts::MAX_ALERTS_BYTES,
        Query::CleanupSummary => cleanup_summary::MAX_SUMMARY_BYTES,
        Query::MeterMeasurement => measurement::MAX_MEASUREMENT_BYTES,
        _ => arc_ipc::learning::MAX_READ_BYTES,
    };
    (value.to_string().len() <= limit)
        .then_some(value)
        .ok_or(JobError::InvalidRequest)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn request(operation: &str, payload: serde_json::Value) -> Request {
        let mut request = Request::new("learning", operation);
        request.payload = payload;
        request
    }

    #[test]
    fn only_the_phase_4_learning_operations_are_routed_here() {
        assert_eq!(
            classify(&request(learning::OPERATION_LEARNING_STATS, json!({}))),
            Some(Ok(Query::LearningStats))
        );
        assert_eq!(
            classify(&request(
                learning::OPERATION_ADAPTIVE_WINDOWS,
                serde_json::Value::Null
            )),
            Some(Ok(Query::AdaptiveWindows))
        );
        assert_eq!(
            classify(&request(
                learning::OPERATION_LEARNING_STATS,
                json!({"x": 1})
            )),
            Some(Err(arc_ipc::ERROR_INVALID_REQUEST))
        );
        assert!(matches!(
            classify(&request(
                trend::OPERATION_METER_TREND,
                json!({"range": "week", "end_ms": 2_000_000_000_000u64})
            )),
            Some(Ok(Query::Trend(_)))
        ));
        assert_eq!(classify(&request("meter.usage_summary", json!({}))), None);
        assert_eq!(
            classify(&request(
                rollback::OPERATION_POLICY_ROLLBACK,
                json!({"expected_version": 0})
            )),
            Some(Ok(Query::Rollback(rollback::RollbackRequest {
                expected_version: 0
            })))
        );
        assert!(matches!(
            classify(&request(
                core_hours::OPERATION_JOBS_PER_CORE_HOUR,
                json!({"range": "day", "end_ms": 2_000_000_000_000u64})
            )),
            Some(Ok(Query::CoreHours(_)))
        ));
        assert_eq!(
            classify(&request(
                learning_effect::OPERATION_LEARNING_EFFECT,
                json!({})
            )),
            Some(Ok(Query::LearningEffect))
        );
        assert_eq!(
            classify(&request(
                pressure_alerts::OPERATION_PRESSURE_ALERTS,
                serde_json::Value::Null
            )),
            Some(Ok(Query::PressureAlerts))
        );
        assert_eq!(
            classify(&request(
                pressure_alerts::OPERATION_PRESSURE_ALERTS,
                json!({"limit": 1})
            )),
            Some(Err(arc_ipc::ERROR_INVALID_REQUEST))
        );
        assert_eq!(
            classify(&request(
                cleanup_summary::OPERATION_CLEANUP_SUMMARY,
                json!({})
            )),
            Some(Ok(Query::CleanupSummary))
        );
        assert_eq!(
            classify(&request(
                measurement::OPERATION_METER_MEASUREMENT,
                json!({})
            )),
            Some(Ok(Query::MeterMeasurement))
        );
        assert_eq!(
            classify(&request(
                cleanup_summary::OPERATION_CLEANUP_SUMMARY,
                json!({"limit": 1})
            )),
            Some(Err(arc_ipc::ERROR_INVALID_REQUEST))
        );
    }
}
