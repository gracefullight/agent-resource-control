//! The supervisor's single report to the observer: a tagged, length-checked
//! binary record. A truncated, extended or unknown record is rejected.
use super::{exit_status, Run, Timing};
use arc_core::process_identity::ProcessIdentity;
use std::io;

/// What the supervisor reports: a run, or a failure to launch it.
pub(super) enum Outcome {
    Run(Run),
    Failed(io::Error),
}

fn put_str(out: &mut Vec<u8>, text: &str) {
    out.extend_from_slice(&(text.len() as u32).to_le_bytes());
    out.extend_from_slice(text.as_bytes());
}

pub(super) fn encode(outcome: &Outcome) -> Vec<u8> {
    let mut out = Vec::new();
    match outcome {
        Outcome::Run(Run::NotStarted { signal }) => {
            out.push(0);
            out.extend_from_slice(&signal.to_le_bytes());
        }
        Outcome::Run(Run::Reaped {
            status,
            cancelled,
            timing,
            root,
        }) => {
            use std::os::unix::process::ExitStatusExt;
            out.push(1);
            out.extend_from_slice(&status.into_raw().to_le_bytes());
            out.extend_from_slice(&cancelled.unwrap_or(0).to_le_bytes());
            for value in [
                timing.started_at_ms,
                timing.finished_at_ms,
                timing.elapsed_ns,
            ] {
                out.extend_from_slice(&value.to_le_bytes());
            }
            out.extend_from_slice(&root.pid.to_le_bytes());
            put_str(&mut out, &root.start_token);
            put_str(&mut out, &root.boot_id);
        }
        Outcome::Run(Run::CleanupIncomplete { error, signal }) => {
            out.push(2);
            out.extend_from_slice(&signal.to_le_bytes());
            put_str(&mut out, &error.to_string());
        }
        Outcome::Failed(error) => {
            out.push(3);
            out.extend_from_slice(&error.raw_os_error().unwrap_or(0).to_le_bytes());
            put_str(&mut out, &error.to_string());
        }
    }
    out
}

struct Reader<'a>(&'a [u8]);
impl Reader<'_> {
    fn take<const N: usize>(&mut self) -> Option<[u8; N]> {
        let (head, tail) = self.0.split_at_checked(N)?;
        self.0 = tail;
        head.try_into().ok()
    }
    fn i32(&mut self) -> Option<i32> {
        self.take().map(i32::from_le_bytes)
    }
    fn u64(&mut self) -> Option<u64> {
        self.take().map(u64::from_le_bytes)
    }
    fn string(&mut self) -> Option<String> {
        let len = u32::from_le_bytes(self.take()?) as usize;
        let (head, tail) = self.0.split_at_checked(len)?;
        self.0 = tail;
        String::from_utf8(head.to_vec()).ok()
    }
}

/// `Err` is the supervisor's report of a failed launch.
pub(super) fn decode(bytes: &[u8]) -> io::Result<Option<Run>> {
    let Some((&tag, rest)) = bytes.split_first() else {
        return Ok(None);
    };
    let mut r = Reader(rest);
    let run = (|| match tag {
        0 => Some(Ok(Run::NotStarted { signal: r.i32()? })),
        1 => {
            let status = exit_status(r.i32()?);
            let cancelled = Some(r.i32()?).filter(|s| *s > 0);
            let timing = Timing {
                started_at_ms: r.u64()?,
                finished_at_ms: r.u64()?,
                elapsed_ns: r.u64()?,
            };
            let pid = u32::from_le_bytes(r.take()?);
            let root = ProcessIdentity {
                pid,
                start_token: r.string()?,
                boot_id: r.string()?,
            };
            Some(Ok(Run::Reaped {
                status,
                cancelled,
                timing,
                root,
            }))
        }
        2 => {
            let signal = r.i32()?;
            let error = io::Error::other(r.string()?);
            Some(Ok(Run::CleanupIncomplete { error, signal }))
        }
        3 => {
            let errno = r.i32()?;
            let message = r.string()?;
            Some(Err(if errno > 0 {
                io::Error::from_raw_os_error(errno)
            } else {
                io::Error::other(message)
            }))
        }
        _ => None,
    })();
    match run {
        Some(Ok(run)) if r.0.is_empty() => Ok(Some(run)),
        Some(Err(error)) => Err(error),
        _ => Ok(None),
    }
}
