//! Additive authenticated reads. These helpers register no daemon handlers and
//! alter none of the existing protocol-1 Traffic/Meter reply shapes.
use crate::{
    jobs::JobId, Request, Response, ERROR_INVALID_REQUEST, PROTOCOL_VERSION, STATUS_ERROR,
    STATUS_OK,
};
pub use arc_policy::*;
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use serde_json::Value;

pub mod launch;

pub const CAPABILITY: &str = "policy.memory.v1";
pub const OPERATION_POLICY_CAPABILITIES: &str = "policy.capabilities";
pub const OPERATION_POLICY_CURRENT: &str = "policy.current";
pub const OPERATION_POLICY_JOB: &str = "policy.job";
pub const ERROR_POLICY_UNAVAILABLE: &str = "POLICY_UNAVAILABLE";
pub const MAX_POLICY_QUERY_BYTES: usize = 512;
pub const POLICY_READ_MAX_BUDGET_MS: u64 = 2000;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Capabilities {
    pub capability: String,
    pub launch_capability: String,
}
impl Capabilities {
    pub fn supported() -> Self {
        Self {
            capability: CAPABILITY.into(),
            launch_capability: launch::CAPABILITY.into(),
        }
    }
    pub fn is_valid(&self) -> bool {
        self.capability == CAPABILITY && self.launch_capability == launch::CAPABILITY
    }
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct JobPolicyRequest {
    pub job_id: JobId,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DecisionAvailability {
    Available,
    NotRecorded,
    Expired,
    NotFound,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct JobPolicyResult {
    pub schema_version: u32,
    pub job_id: JobId,
    /// Recomputed from the current bounded observation at read time.
    pub effective: EffectivePolicy,
    pub decision_availability: DecisionAvailability,
    /// Historical facts as committed for this job, with their original age.
    pub last_decision: Option<RecordedDecision>,
}
impl JobPolicyResult {
    pub fn is_valid(&self) -> bool {
        self.schema_version == POLICY_SCHEMA_VERSION
            && self.effective.is_valid()
            && (self.decision_availability == DecisionAvailability::Available)
                == self.last_decision.is_some()
            && self
                .last_decision
                .as_ref()
                .is_none_or(RecordedDecision::is_valid)
    }
}

pub(super) fn object_tree(value: &Value) -> bool {
    match value {
        Value::Array(_) => false,
        Value::Object(map) => map.values().all(object_tree),
        _ => true,
    }
}
/// The one array a decoded payload may carry: the exclusive-resource claims
/// of a job request's negotiated scheduling carrier (Phase 4 traffic polish,
/// TRF-017), at most `MAX_CLAIMS` flat objects. Every other value of every
/// payload stays an object tree, as before.
const CLAIMS: &str = "/request/scheduling/claims";
fn request_tree(value: &Value) -> bool {
    let Some(Value::Array(claims)) = value.pointer(CLAIMS) else {
        return object_tree(value);
    };
    if claims.len() > arc_detector::admission_facts::MAX_CLAIMS
        || !claims
            .iter()
            .all(|claim| claim.is_object() && object_tree(claim))
    {
        return false;
    }
    let mut rest = value.clone();
    if let Some(slot) = rest.pointer_mut(CLAIMS) {
        *slot = Value::Null;
    }
    object_tree(&rest)
}
pub(super) fn decode<T: DeserializeOwned>(
    value: &Value,
    maximum: usize,
) -> Result<T, &'static str> {
    if !value.is_object()
        || !request_tree(value)
        || serde_json::to_vec(value).map_or(true, |bytes| bytes.len() > maximum)
    {
        return Err(ERROR_INVALID_REQUEST);
    }
    T::deserialize(value).map_err(|_| ERROR_INVALID_REQUEST)
}
pub fn decode_empty(payload: &Value) -> Result<(), &'static str> {
    payload.is_null().then_some(()).ok_or(ERROR_INVALID_REQUEST)
}
pub fn decode_job_request(payload: &Value) -> Result<JobPolicyRequest, &'static str> {
    decode(payload, MAX_POLICY_QUERY_BYTES)
}
pub fn decode_current(payload: &Value) -> Result<EffectivePolicy, &'static str> {
    let policy: EffectivePolicy = decode(payload, MAX_POLICY_BYTES)?;
    policy
        .is_valid()
        .then_some(policy)
        .ok_or(ERROR_INVALID_REQUEST)
}
pub fn decode_job(payload: &Value, job_id: &JobId) -> Result<JobPolicyResult, &'static str> {
    let result: JobPolicyResult = decode(payload, MAX_POLICY_BYTES)?;
    (result.is_valid() && result.job_id == *job_id)
        .then_some(result)
        .ok_or(ERROR_INVALID_REQUEST)
}
pub fn capabilities_request(request_id: impl Into<String>) -> Request {
    Request::new(request_id, OPERATION_POLICY_CAPABILITIES)
}
pub fn current_request(request_id: impl Into<String>) -> Request {
    Request::new(request_id, OPERATION_POLICY_CURRENT)
}
pub fn job_request(request_id: impl Into<String>, job_id: &JobId) -> Request {
    let mut request = Request::new(request_id, OPERATION_POLICY_JOB);
    request.payload = serde_json::json!({ "job_id": job_id });
    request
}
fn valid_request(request: &Request, operation: &str) -> Result<(), &'static str> {
    if request.protocol_version != PROTOCOL_VERSION {
        return Err(crate::ERROR_PROTOCOL_INCOMPATIBLE);
    }
    (request.operation == operation)
        .then_some(())
        .ok_or(ERROR_INVALID_REQUEST)
}
pub fn capabilities_response(request: &Request) -> Response {
    let result = (|| {
        valid_request(request, OPERATION_POLICY_CAPABILITIES)?;
        decode_empty(&request.payload)?;
        Ok(serde_json::json!(Capabilities::supported()))
    })();
    reply(request, result)
}
pub fn current_response(request: &Request, policy: &EffectivePolicy) -> Response {
    let result = (|| {
        valid_request(request, OPERATION_POLICY_CURRENT)?;
        decode_empty(&request.payload)?;
        let value = serde_json::to_value(policy).map_err(|_| ERROR_INVALID_REQUEST)?;
        decode_current(&value)?;
        Ok(value)
    })();
    reply(request, result)
}
pub fn job_response(request: &Request, policy: &JobPolicyResult) -> Response {
    let result = (|| {
        valid_request(request, OPERATION_POLICY_JOB)?;
        let query = decode_job_request(&request.payload)?;
        let value = serde_json::to_value(policy).map_err(|_| ERROR_INVALID_REQUEST)?;
        decode_job(&value, &query.job_id)?;
        Ok(value)
    })();
    reply(request, result)
}
fn reply(request: &Request, value: Result<Value, &'static str>) -> Response {
    match value {
        Ok(value) => Response::ok(&request.request_id, value),
        Err(code) => Response::error(&request.request_id, code),
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PolicyReadError {
    Unsupported,
    Unavailable,
    Protocol,
    InvalidReply,
}
fn response_value<'a>(
    request: &Request,
    response: &'a Response,
    operation: &str,
) -> Result<&'a Value, PolicyReadError> {
    if request.protocol_version != PROTOCOL_VERSION || response.protocol_version != PROTOCOL_VERSION
    {
        return Err(PolicyReadError::Protocol);
    }
    if request.operation != operation || request.request_id != response.request_id {
        return Err(PolicyReadError::InvalidReply);
    }
    match (response.status.as_str(), &response.result, &response.error) {
        (STATUS_OK, Some(value), None) => Ok(value),
        (STATUS_ERROR, None, Some(error)) => Err(match error.code.as_str() {
            crate::ERROR_UNSUPPORTED_CAPABILITY => PolicyReadError::Unsupported,
            ERROR_POLICY_UNAVAILABLE => PolicyReadError::Unavailable,
            crate::ERROR_PROTOCOL_INCOMPATIBLE => PolicyReadError::Protocol,
            _ => PolicyReadError::InvalidReply,
        }),
        _ => Err(PolicyReadError::InvalidReply),
    }
}
pub fn interpret_capabilities(
    request: &Request,
    response: &Response,
) -> Result<Capabilities, PolicyReadError> {
    decode_empty(&request.payload).map_err(|_| PolicyReadError::InvalidReply)?;
    let value = response_value(request, response, OPERATION_POLICY_CAPABILITIES)?;
    let capabilities: Capabilities =
        decode(value, MAX_POLICY_QUERY_BYTES).map_err(|_| PolicyReadError::InvalidReply)?;
    capabilities
        .is_valid()
        .then_some(capabilities)
        .ok_or(PolicyReadError::InvalidReply)
}
pub fn interpret_current(
    request: &Request,
    response: &Response,
) -> Result<EffectivePolicy, PolicyReadError> {
    decode_empty(&request.payload).map_err(|_| PolicyReadError::InvalidReply)?;
    let value = response_value(request, response, OPERATION_POLICY_CURRENT)?;
    decode_current(value).map_err(|_| PolicyReadError::InvalidReply)
}
pub fn interpret_job(
    request: &Request,
    response: &Response,
) -> Result<JobPolicyResult, PolicyReadError> {
    let query = decode_job_request(&request.payload).map_err(|_| PolicyReadError::InvalidReply)?;
    let value = response_value(request, response, OPERATION_POLICY_JOB)?;
    decode_job(value, &query.job_id).map_err(|_| PolicyReadError::InvalidReply)
}

#[cfg(test)]
mod claims_tests {
    use super::*;
    use serde_json::json;

    /// TRF-017: a job request carrying claims decodes on every job route;
    /// any other array, a nested array or more than `MAX_CLAIMS` claims is
    /// still refused.
    #[test]
    fn only_the_bounded_claims_array_of_a_job_request_is_accepted() {
        let claim = json!({"kind": "port", "key": "5173"});
        let request = |claims: Value| {
            json!({"action": "TRAFFIC", "request": {"action": "ENQUEUE",
                "classification": {"classification": "TEST", "locality": "HOST_LOCAL",
                    "reason": "CARGO_TEST", "uncertainty": "NONE"},
                "job_id": "a".repeat(32), "lineage_context": null,
                "observer": {"boot_id": "00000000-0000-0000-0000-000000000001",
                    "pid": 1, "start_token": "1"},
                "scheduling": {"claims": claims, "foreground": "unknown"}}})
        };
        let one = request(json!([claim.clone()]));
        assert!(crate::governor::decode_job(&one).is_ok());
        assert!(crate::traffic::long_lease::decode_job(
            crate::traffic::long_lease::OPERATION_JOB,
            &one
        )
        .is_err_and(|e| e == ERROR_INVALID_REQUEST));
        let mut other = one.clone();
        other["request"]["project"] = json!(["x"]);
        assert!(crate::governor::decode_job(&other).is_err());
        assert!(
            crate::governor::decode_job(&request(json!([{"kind": ["port"], "key": "1"}]))).is_err()
        );
        assert!(crate::governor::decode_job(&request(json!([claim.clone(), 1]))).is_err());
        let many: Vec<Value> = (1..=17)
            .map(|p| json!({"kind": "port", "key": p.to_string()}))
            .collect();
        assert!(crate::governor::decode_job(&request(json!(many))).is_err());
        assert!(decode::<Value>(&json!({"other": [1]}), 1024).is_err());
    }
}
