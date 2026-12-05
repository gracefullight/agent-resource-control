//! The policy-capable adapter retains the shared transport admission.
use super::*;

#[cfg(test)]
pub(crate) async fn handle_connection<D, F>(
    stream: UnixStream,
    limits: RuntimeLimits,
    requests: Requests,
    metrics: Arc<RuntimeMetrics>,
    doctor: D,
) where
    D: Fn(std::time::Instant) -> F,
    F: Future<Output = DoctorOutcome>,
{
    handle_with_jobs(stream, limits, requests, metrics, doctor, |_, _| async {
        Err(arc_ipc::ERROR_UNSUPPORTED_CAPABILITY)
    })
    .await;
}

#[cfg(test)]
pub(crate) async fn handle_with_jobs<D, F, J, G>(
    stream: UnixStream,
    limits: RuntimeLimits,
    requests: Requests,
    metrics: Arc<RuntimeMetrics>,
    doctor: D,
    jobs: J,
) where
    D: Fn(std::time::Instant) -> F,
    F: Future<Output = DoctorOutcome>,
    J: Fn(arc_ipc::jobs::LifecycleRequest, std::time::Instant) -> G,
    G: Future<Output = Result<serde_json::Value, &'static str>>,
{
    handle_inner(
        stream,
        limits,
        requests,
        metrics,
        doctor,
        jobs,
        TrafficHandler {
            enabled: false,
            handle: |_, _, _| async { Err(arc_ipc::ERROR_UNSUPPORTED_CAPABILITY) },
            meter: None,
            meter_jobs: None,
            policy: None,
            reaper: None,
            audit: None,
        },
    )
    .await;
}

#[cfg(test)]
#[allow(dead_code)] // The standalone Traffic target uses this legacy test adapter.
pub(crate) async fn handle_with_traffic<D, F, J, G, T, H>(
    stream: UnixStream,
    limits: RuntimeLimits,
    requests: Requests,
    metrics: Arc<RuntimeMetrics>,
    doctor: D,
    jobs: J,
    traffic: T,
) where
    D: Fn(std::time::Instant) -> F,
    F: Future<Output = DoctorOutcome>,
    J: Fn(arc_ipc::jobs::LifecycleRequest, std::time::Instant) -> G,
    G: Future<Output = Result<serde_json::Value, &'static str>>,
    T: Fn(arc_ipc::traffic::JobRequest, u32, std::time::Instant) -> H,
    H: Future<Output = Result<serde_json::Value, &'static str>>,
{
    handle_with_meter(
        stream,
        limits,
        requests,
        metrics,
        doctor,
        jobs,
        (traffic, None),
    )
    .await;
}

#[cfg(test)]
pub(crate) async fn handle_with_meter<D, F, J, G, T, H>(
    stream: UnixStream,
    limits: RuntimeLimits,
    requests: Requests,
    metrics: Arc<RuntimeMetrics>,
    doctor: D,
    jobs: J,
    traffic: (T, Option<arc_meter::SnapshotReader>),
) where
    D: Fn(std::time::Instant) -> F,
    F: Future<Output = DoctorOutcome>,
    J: Fn(arc_ipc::jobs::LifecycleRequest, std::time::Instant) -> G,
    G: Future<Output = Result<serde_json::Value, &'static str>>,
    T: Fn(arc_ipc::traffic::JobRequest, u32, std::time::Instant) -> H,
    H: Future<Output = Result<serde_json::Value, &'static str>>,
{
    handle_with_job_meter(
        stream,
        limits,
        requests,
        metrics,
        doctor,
        jobs,
        (traffic.0, traffic.1, None),
    )
    .await;
}

#[cfg(test)]
pub(crate) async fn handle_with_job_meter<D, F, J, G, T, H>(
    stream: UnixStream,
    limits: RuntimeLimits,
    requests: Requests,
    metrics: Arc<RuntimeMetrics>,
    doctor: D,
    jobs: J,
    traffic: (
        T,
        Option<arc_meter::SnapshotReader>,
        Option<crate::job_meter_dispatch::Handler>,
    ),
) where
    D: Fn(std::time::Instant) -> F,
    F: Future<Output = DoctorOutcome>,
    J: Fn(arc_ipc::jobs::LifecycleRequest, std::time::Instant) -> G,
    G: Future<Output = Result<serde_json::Value, &'static str>>,
    T: Fn(arc_ipc::traffic::JobRequest, u32, std::time::Instant) -> H,
    H: Future<Output = Result<serde_json::Value, &'static str>>,
{
    handle_with_policy(
        stream, limits, requests, metrics, doctor, jobs, traffic, None,
    )
    .await;
}

#[allow(clippy::too_many_arguments, dead_code)] // Used by test supervisors.
pub(crate) async fn handle_with_policy<D, F, J, G, T, H>(
    stream: UnixStream,
    limits: RuntimeLimits,
    requests: Requests,
    metrics: Arc<RuntimeMetrics>,
    doctor: D,
    jobs: J,
    traffic: (
        T,
        Option<arc_meter::SnapshotReader>,
        Option<crate::job_meter_dispatch::Handler>,
    ),
    policy: Option<policy_dispatch::Handler>,
) where
    D: Fn(std::time::Instant) -> F,
    F: Future<Output = DoctorOutcome>,
    J: Fn(arc_ipc::jobs::LifecycleRequest, std::time::Instant) -> G,
    G: Future<Output = Result<serde_json::Value, &'static str>>,
    T: Fn(arc_ipc::traffic::JobRequest, u32, std::time::Instant) -> H,
    H: Future<Output = Result<serde_json::Value, &'static str>>,
{
    handle_with_reaper(
        stream, limits, requests, metrics, doctor, jobs, traffic, policy, None,
    )
    .await;
}

/// The resident supervisor additionally accepts Reaper registrations when its
/// explicitly configured bounded Reaper is running.
#[allow(clippy::too_many_arguments)]
pub(crate) async fn handle_with_reaper<D, F, J, G, T, H>(
    stream: UnixStream,
    limits: RuntimeLimits,
    requests: Requests,
    metrics: Arc<RuntimeMetrics>,
    doctor: D,
    jobs: J,
    traffic: (
        T,
        Option<arc_meter::SnapshotReader>,
        Option<crate::job_meter_dispatch::Handler>,
    ),
    policy: Option<policy_dispatch::Handler>,
    reaper: Option<reaper_dispatch::Handler>,
) where
    D: Fn(std::time::Instant) -> F,
    F: Future<Output = DoctorOutcome>,
    J: Fn(arc_ipc::jobs::LifecycleRequest, std::time::Instant) -> G,
    G: Future<Output = Result<serde_json::Value, &'static str>>,
    T: Fn(arc_ipc::traffic::JobRequest, u32, std::time::Instant) -> H,
    H: Future<Output = Result<serde_json::Value, &'static str>>,
{
    handle_with_audit(
        stream, limits, requests, metrics, doctor, jobs, traffic, policy, reaper, None,
    )
    .await;
}

/// The resident supervisor supplies the existing writer to audit dispatchers.
#[allow(clippy::too_many_arguments)]
pub(crate) async fn handle_with_audit<D, F, J, G, T, H>(
    stream: UnixStream,
    limits: RuntimeLimits,
    requests: Requests,
    metrics: Arc<RuntimeMetrics>,
    doctor: D,
    jobs: J,
    traffic: (
        T,
        Option<arc_meter::SnapshotReader>,
        Option<crate::job_meter_dispatch::Handler>,
    ),
    policy: Option<policy_dispatch::Handler>,
    reaper: Option<reaper_dispatch::Handler>,
    audit: Option<audit_handler::Handler>,
) where
    D: Fn(std::time::Instant) -> F,
    F: Future<Output = DoctorOutcome>,
    J: Fn(arc_ipc::jobs::LifecycleRequest, std::time::Instant) -> G,
    G: Future<Output = Result<serde_json::Value, &'static str>>,
    T: Fn(arc_ipc::traffic::JobRequest, u32, std::time::Instant) -> H,
    H: Future<Output = Result<serde_json::Value, &'static str>>,
{
    handle_inner(
        stream,
        limits,
        requests,
        metrics,
        doctor,
        jobs,
        TrafficHandler {
            enabled: true,
            handle: traffic.0,
            meter: traffic.1,
            meter_jobs: traffic.2,
            policy,
            reaper,
            audit,
        },
    )
    .await;
}
