//! ReaperExecutor: ask the supervising wrapper to signal its own child.
//!
//! This daemon never calls kill on a job child. A lost endpoint, a dead or
//! unauthenticated wrapper, or any unreadable reply results in no signal
//! request being counted as delivered. The request write holds a start
//! permit (SAFE-013): with the Governor master switch committed OFF, nothing
//! is written.
use super::registry::{endpoint_peer, Capability};
use crate::sweep::start_guard::{self, Point};
use arc_ipc::{
    jobs::JobId,
    reaper::{ActionOutcome, ActionRequest, ActionResult, ChildEvidence, Refusal, Signal},
};
use std::time::{Duration, Instant};

pub(super) enum Reply {
    Signaled,
    Refused(Refusal),
    /// Nothing reached the wrapper.
    Unreachable(&'static str),
    /// The request may have been delivered; no reply confirmed its outcome.
    Unconfirmed,
    /// SAFE-013: the committed Governor master switch was OFF at the start;
    /// nothing was written to the wrapper.
    GloballyOff,
}

/// Ask the wrapper to deliver `signal`. Each step gets `budget` from its own
/// start, so the fixture start barrier never shortens the round trip.
pub(super) async fn request(
    job_id: &JobId,
    capability: &Capability,
    child: ChildEvidence,
    signal: Signal,
    budget: Duration,
) -> Reply {
    let point = match signal {
        Signal::Term => Point::ReaperTerm,
        Signal::Kill => Point::ReaperKill,
    };
    // Observed after the durable claim and before the connection.
    if start_guard::wait(point).await.is_err() {
        return Reply::Unreachable("START_BARRIER_FAILED");
    }
    let stream = match endpoint_peer(
        &capability.endpoint,
        &capability.observer,
        Instant::now() + budget,
    )
    .await
    {
        Ok(stream) => stream,
        Err(reason) => return Reply::Unreachable(reason),
    };
    let Ok(nonce) = arc_core::process_identity::random_job_id() else {
        return Reply::Unreachable("ENDPOINT_UNAVAILABLE");
    };
    let action = ActionRequest {
        kind: arc_ipc::reaper::ACTION_KIND.into(),
        nonce: nonce.clone(),
        token: capability.token.clone(),
        job_id: job_id.clone(),
        child,
        signal,
    };
    let Ok(body) = serde_json::to_vec(&action) else {
        return Reply::Unreachable("ENDPOINT_UNAVAILABLE");
    };
    if body.is_empty() || body.len() > arc_ipc::MAX_FRAME_BYTES as usize {
        return Reply::Unreachable("ENDPOINT_UNAVAILABLE");
    }
    let end = {
        // Only the request write is ordered against a switch commit; the
        // wrapper's reply is awaited after the permit is released. The write
        // budget starts once the permit is held, so a wait for a commit to
        // be published never shortens it.
        let Some(_permit) = start_guard::begin() else {
            return Reply::GloballyOff;
        };
        let end = tokio::time::Instant::now() + budget;
        // Fixture daemon only: the request about to be written.
        super::fixture::emitted(match signal {
            Signal::Term => "TERM",
            Signal::Kill => "KILL",
        });
        match send(&stream, &body, end).await {
            Ok(()) => end,
            Err(Undelivered) => return Reply::Unreachable("ENDPOINT_UNAVAILABLE"),
            Err(MaybeDelivered) => return Reply::Unconfirmed,
        }
    };
    let Ok(length) = crate::transport::read_header(&stream, end).await else {
        return Reply::Unconfirmed;
    };
    let Ok(reply) = crate::transport::read_body(&stream, length, end).await else {
        return Reply::Unconfirmed;
    };
    // Injected fault `action-reply`: the request was delivered and answered,
    // and this daemon behaves as if it never read the answer.
    if super::fixture::fault("action-reply").is_some() {
        return Reply::Unconfirmed;
    }
    match serde_json::from_slice::<ActionResult>(&reply) {
        Ok(result) if result.kind == arc_ipc::reaper::RESULT_KIND && result.nonce == nonce => {
            match result.outcome {
                ActionOutcome::Signaled {} => Reply::Signaled,
                ActionOutcome::Refused { reason } => Reply::Refused(reason),
            }
        }
        _ => Reply::Unconfirmed,
    }
}

/// Why a request frame was not completely written.
#[derive(Debug, PartialEq, Eq)]
enum Unsent {
    /// No byte of the body reached the wrapper.
    Undelivered,
    /// Part of the body may have reached the wrapper.
    MaybeDelivered,
}
use Unsent::{MaybeDelivered, Undelivered};

/// Write one length-prefixed request frame before `end`.
async fn send(
    stream: &tokio::net::UnixStream,
    body: &[u8],
    end: tokio::time::Instant,
) -> Result<(), Unsent> {
    write_all(stream, &(body.len() as u32).to_be_bytes(), end)
        .await
        .map_err(|_| Undelivered)?;
    // A partial body write is indistinguishable from delivery.
    write_all(stream, body, end)
        .await
        .map_err(|_| MaybeDelivered)
}

/// The deadline is checked before and after each readiness wait, as in
/// `transport`: readiness reported after `end` writes nothing.
async fn write_all(
    stream: &tokio::net::UnixStream,
    bytes: &[u8],
    end: tokio::time::Instant,
) -> std::io::Result<()> {
    let mut written = 0;
    while written < bytes.len() {
        crate::transport::check_deadline(end)?;
        tokio::time::timeout_at(end, stream.writable())
            .await
            .map_err(|_| std::io::Error::from(std::io::ErrorKind::TimedOut))??;
        crate::transport::check_deadline(end)?;
        match stream.try_write(&bytes[written..]) {
            Ok(0) => return Err(std::io::ErrorKind::WriteZero.into()),
            Ok(n) => written += n,
            Err(e)
                if matches!(
                    e.kind(),
                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::Interrupted
                ) => {}
            Err(e) => return Err(e),
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{send, Undelivered};
    use tokio::{net::UnixStream, time::Instant};

    fn nothing_arrived(peer: &UnixStream) {
        let mut buffer = [0; 16];
        assert_eq!(
            peer.try_read(&mut buffer).unwrap_err().kind(),
            std::io::ErrorKind::WouldBlock
        );
    }

    #[tokio::test]
    async fn an_expired_deadline_on_a_writable_socket_emits_no_frame() {
        let (stream, peer) = UnixStream::pair().unwrap();
        // The socket is writable at once; the deadline has already passed.
        stream.writable().await.unwrap();
        let end = Instant::now();
        assert_eq!(send(&stream, b"{}", end).await, Err(Undelivered));
        nothing_arrived(&peer);
        // A live deadline delivers the whole frame.
        let end = Instant::now() + std::time::Duration::from_secs(60);
        assert_eq!(send(&stream, b"{}", end).await, Ok(()));
        let mut frame = [0; 6];
        peer.readable().await.unwrap();
        assert_eq!(peer.try_read(&mut frame).unwrap(), 6);
        assert_eq!(&frame, b"\0\0\0\x02{}");
        nothing_arrived(&peer);
    }
}
