//! Project the negotiated vendor summary without exposing private wire fields.
use super::{DesktopBridge, Endpoint, READ_DEADLINE};
use crate::{
    dto::Received,
    error::{DesktopError, ErrorCode},
};
use arc_ipc::meter::usage::{
    Bucket, GroupByV2, UsageQueryV2, UsageSummaryV2, ADVERTISEMENT_V2, CODEX_ADVERTISEMENT,
    MAX_USAGE_SUMMARY_BYTES, OPERATION_USAGE_SUMMARY_V2, OPERATION_USAGE_SUMMARY_V3,
    SCHEMA_VERSION,
};
use serde_json::{json, Value};
use std::{collections::BTreeMap, time::Instant};

const DAY_MS: u64 = 86_400_000;
const MAX_SAFE: u64 = 9_007_199_254_740_991;

fn invalid() -> DesktopError {
    DesktopError::new(ErrorCode::InvalidReply)
}

impl DesktopBridge {
    pub fn meter_vendor_resources(&self) -> Result<Received<Value>, DesktopError> {
        self.sync_read(Self::read_vendor_resources)
    }

    pub async fn meter_vendor_resources_async(&self) -> Result<Received<Value>, DesktopError> {
        self.blocking(Self::read_vendor_resources).await
    }

    #[cfg(unix)]
    fn read_vendor_resources(&self) -> Result<Received<Value>, DesktopError> {
        use arc_ipc::client::{advertisement::holder, exchange_until, Continuity, ExchangeOptions};
        let socket = match &self.0.endpoint {
            Endpoint::System => {
                arc_core::socket_path().map_err(|_| DesktopError::new(ErrorCode::Local))?
            }
            Endpoint::Socket(path) => path.clone(),
        };
        let (advertisement, operation, pid) = [
            (CODEX_ADVERTISEMENT, OPERATION_USAGE_SUMMARY_V3),
            (ADVERTISEMENT_V2, OPERATION_USAGE_SUMMARY_V2),
        ]
        .into_iter()
        .find_map(|(advertisement, operation)| {
            holder(&socket, advertisement).map(|pid| (advertisement, operation, pid))
        })
        .ok_or_else(|| DesktopError::new(ErrorCode::Unsupported))?;
        let to_ms = (self.0.clock)();
        if to_ms == 0 || to_ms > arc_ipc::jobs::MAX_TIMESTAMP {
            return Err(DesktopError::new(ErrorCode::Local));
        }
        let query = UsageQueryV2 {
            by: GroupByV2::Vendor,
            from_ms: to_ms.saturating_sub(DAY_MS),
            to_ms,
            bucket: Bucket::Day,
        };
        let mut request = arc_ipc::Request::new(
            format!("desktop-vendor-{}-{to_ms}", std::process::id()),
            operation,
        );
        request.payload = json!(query);
        let continuity = Continuity::default();
        let value = exchange_until(
            &socket,
            &request,
            Instant::now() + READ_DEADLINE,
            &|| self.is_shutdown(),
            &mut false,
            ExchangeOptions {
                continuity: Some(&continuity),
                retry_busy: false,
            },
        )
        .map_err(DesktopError::from)?;
        if continuity.identity().map(|identity| identity.pid) != Some(pid)
            || holder(&socket, advertisement) != Some(pid)
        {
            return Err(DesktopError::new(ErrorCode::Unsupported));
        }
        self.received(project(&value, &query)?)
    }

    #[cfg(not(unix))]
    fn read_vendor_resources(&self) -> Result<Received<Value>, DesktopError> {
        Err(DesktopError::new(ErrorCode::Unsupported))
    }
}

#[derive(Default)]
struct Metric {
    value: Option<f64>,
    measured: u64,
    eligible: u64,
    partial: bool,
    tree: bool,
    waited: bool,
}

impl Metric {
    fn add(&mut self, value: &Value, peak: bool, cpu: bool) -> Result<(), DesktopError> {
        let object = value.as_object().ok_or_else(invalid)?;
        if !object.contains_key("value") || !object.contains_key("reason") {
            return Err(invalid());
        }
        let measured = number(object.get("measured_jobs"))?;
        let eligible = number(object.get("eligible_jobs"))?;
        if measured > eligible {
            return Err(invalid());
        }
        let availability = value["availability"].as_str().ok_or_else(invalid)?;
        let basis = value["basis"].as_str().ok_or_else(invalid)?;
        if cpu {
            match basis {
                "tree_samples" | "waited_rusage" | "tree_samples_and_waited_rusage" => {}
                _ => return Err(invalid()),
            }
        } else if basis != "tree_samples" {
            return Err(invalid());
        }
        let datum = &value["value"];
        let v = if datum.is_null() {
            None
        } else {
            let n = datum
                .as_f64()
                .filter(|n| n.is_finite() && *n >= 0.0 && *n <= MAX_SAFE as f64)
                .ok_or_else(invalid)?;
            if !cpu && n.fract() != 0.0 {
                return Err(invalid());
            }
            Some(n)
        };
        match (availability, v) {
            ("unavailable", None) if measured == 0 && value["reason"].as_str().is_some() => {}
            ("partial", Some(_)) if measured > 0 && value["reason"].is_null() => {
                self.partial = true
            }
            ("complete", Some(_))
                if measured > 0 && measured == eligible && value["reason"].is_null() => {}
            _ => return Err(invalid()),
        }
        self.measured = checked(self.measured, measured)?;
        self.eligible = checked(self.eligible, eligible)?;
        if let Some(v) = v {
            if cpu {
                self.tree |= matches!(basis, "tree_samples" | "tree_samples_and_waited_rusage");
                self.waited |= matches!(basis, "waited_rusage" | "tree_samples_and_waited_rusage");
            }
            let combined = self
                .value
                .map_or(v, |old| if peak { old.max(v) } else { old + v });
            if !combined.is_finite() || combined > MAX_SAFE as f64 {
                return Err(invalid());
            }
            self.value = Some(combined);
        }
        Ok(())
    }

    fn output(&self, cpu: bool) -> Value {
        let availability = if self.value.is_none() {
            "unavailable"
        } else if self.partial || self.measured < self.eligible {
            "partial"
        } else {
            "complete"
        };
        let basis = if !cpu || !self.waited {
            "tree_samples"
        } else if self.waited && !self.tree {
            "waited_rusage"
        } else {
            "tree_samples_and_waited_rusage"
        };
        json!({ "value": self.value, "availability": availability, "basis": basis,
            "reason": if self.value.is_none() { Some(if self.eligible == 0 { "no_eligible_jobs" } else if cpu { "no_recorded_report" } else { "not_sampled" }) } else { None },
            "measured_jobs": self.measured, "eligible_jobs": self.eligible })
    }
}

#[derive(Default)]
struct Vendor {
    jobs: u64,
    cpu: Metric,
    peak: Metric,
    written: Metric,
}

fn number(value: Option<&Value>) -> Result<u64, DesktopError> {
    value
        .and_then(Value::as_u64)
        .filter(|n| *n <= MAX_SAFE)
        .ok_or_else(invalid)
}
fn checked(a: u64, b: u64) -> Result<u64, DesktopError> {
    a.checked_add(b)
        .filter(|n| *n <= MAX_SAFE)
        .ok_or_else(invalid)
}

fn project(value: &Value, query: &UsageQueryV2) -> Result<Value, DesktopError> {
    if serde_json::to_vec(value).map_or(true, |bytes| bytes.len() > MAX_USAGE_SUMMARY_BYTES) {
        return Err(invalid());
    }
    let summary: UsageSummaryV2 = serde_json::from_value(value.clone()).map_err(|_| invalid())?;
    if summary.schema_version != SCHEMA_VERSION
        || summary.query != *query
        || summary.generated_at_ms > MAX_SAFE
        || summary.attribution.as_ref().is_some_and(|a| !a.is_valid())
    {
        return Err(invalid());
    }
    let mut vendors = BTreeMap::<String, Vendor>::new();
    let mut seen = std::collections::BTreeSet::new();
    let mut remote_jobs = 0;
    for group in summary.groups {
        let name = group["vendor"]
            .as_str()
            .filter(|name| {
                *name == "none"
                    || arc_ipc::jobs::usage::Vendor::ALL
                        .iter()
                        .any(|v| v.as_str() == *name)
            })
            .ok_or_else(invalid)?;
        let start = number(group.get("bucket_start_ms"))?;
        let end = number(group.get("bucket_end_ms"))?;
        if start % DAY_MS != 0
            || end != start.saturating_add(DAY_MS)
            || end <= query.from_ms
            || start >= query.to_ms
            || !seen.insert((name.to_owned(), start))
        {
            return Err(invalid());
        }
        let local = &group["local"];
        let jobs = number(local.get("job.count").and_then(|c| c.get("total")))?;
        remote_jobs = checked(
            remote_jobs,
            number(
                group
                    .get("remote")
                    .and_then(|r| r.get("job.count"))
                    .and_then(|c| c.get("total")),
            )?,
        )?;
        if jobs == 0 {
            continue;
        }
        for key in ["cpu_core_seconds", "memory_peak_bytes", "disk_write_bytes"] {
            if number(local.get(key).and_then(|m| m.get("eligible_jobs")))? > jobs {
                return Err(invalid());
            }
        }
        let entry = vendors.entry(name.to_owned()).or_default();
        entry.jobs = checked(entry.jobs, jobs)?;
        entry.cpu.add(&local["cpu_core_seconds"], false, true)?;
        entry.peak.add(&local["memory_peak_bytes"], true, false)?;
        entry
            .written
            .add(&local["disk_write_bytes"], false, false)?;
    }
    let groups: Vec<_> = vendors.into_iter().map(|(vendor, value)| json!({
        "vendor": vendor, "jobs": value.jobs, "cpu_core_seconds": value.cpu.output(true),
        "memory_peak_bytes": value.peak.output(false), "disk_write_bytes": value.written.output(false),
    })).collect();
    Ok(
        json!({"from_ms": query.from_ms, "to_ms": query.to_ms, "groups": groups,
        "remote_jobs": remote_jobs,
        "active_sessions": {"value": null, "availability": "unavailable", "reason": "session_state_not_observed"}}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn metric(
        value: Value,
        availability: &str,
        basis: &str,
        reason: Value,
        measured: u64,
        eligible: u64,
    ) -> Value {
        json!({"value":value,"availability":availability,"basis":basis,"reason":reason,
            "measured_jobs":measured,"eligible_jobs":eligible})
    }

    fn group(start: u64, cpu: Value, peak: Value, writes: Value) -> Value {
        json!({"vendor":"claude-code","bucket_start_ms":start,"bucket_end_ms":start+DAY_MS,
            "local":{"job.count":{"total":1},"cpu_core_seconds":cpu,"memory_peak_bytes":peak,"disk_write_bytes":writes},
            "remote":{"job.count":{"total":1}}})
    }

    #[test]
    fn vendor_projection_aggregates_buckets_without_adding_peaks_and_preserves_quality() {
        let query = UsageQueryV2 {
            by: GroupByV2::Vendor,
            from_ms: DAY_MS - 10,
            to_ms: DAY_MS + 10,
            bucket: Bucket::Day,
        };
        let summary = json!({"schema_version":1,"query":query,"generated_at_ms":query.to_ms,
        "groups":[
            group(0, metric(json!(3.0),"partial","waited_rusage",Value::Null,1,1),
                metric(json!(900),"partial","tree_samples",Value::Null,1,1),
                metric(json!(100),"partial","tree_samples",Value::Null,1,1)),
            group(DAY_MS, metric(json!(2.0),"partial","tree_samples",Value::Null,1,1),
                metric(json!(600),"partial","tree_samples",Value::Null,1,1),
                metric(Value::Null,"unavailable","tree_samples",json!("not_sampled"),0,1)),
        ]});
        let result = project(&summary, &query).unwrap();
        let group = &result["groups"][0];
        assert_eq!(group["jobs"], 2);
        assert_eq!(group["cpu_core_seconds"]["value"], json!(5.0));
        assert_eq!(
            group["cpu_core_seconds"]["basis"],
            "tree_samples_and_waited_rusage"
        );
        assert_eq!(group["memory_peak_bytes"]["value"], json!(900.0));
        assert_eq!(group["disk_write_bytes"]["value"], json!(100.0));
        assert_eq!(group["disk_write_bytes"]["availability"], "partial");
        assert_eq!(group["disk_write_bytes"]["measured_jobs"], 1);
        assert_eq!(group["disk_write_bytes"]["eligible_jobs"], 2);
        assert_eq!(result["remote_jobs"], 2);
        let mut duplicate = summary.clone();
        duplicate["groups"]
            .as_array_mut()
            .unwrap()
            .push(summary["groups"][0].clone());
        assert_eq!(
            project(&duplicate, &query).unwrap_err().code,
            ErrorCode::InvalidReply
        );
        let mut malformed = summary;
        malformed["groups"][0]["local"]["cpu_core_seconds"]
            .as_object_mut()
            .unwrap()
            .remove("value");
        assert_eq!(
            project(&malformed, &query).unwrap_err().code,
            ErrorCode::InvalidReply
        );
    }
}
