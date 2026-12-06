//! Phase 5 Lane C (NFR-028; SRS §11.6 Safety Envelope): the power hold in
//! the learned decisions. The rules and the published holds are
//! `arc_policy::learning::power`; the Meter worker publishes them on its
//! existing cadence. Called only while `learning.enabled` is ON (the
//! admission and completion hooks), so Learning OFF freezes this input.
//!
//! Under a hold (on battery, Low Power Mode, serious thermal pressure):
//! - [`cap`]: an admission does not use a learned window above the static
//!   (L0) one; a shrink still applies (growth itself is held in
//!   `adaptive::assess`, exploration in `explore::decide`);
//! - [`stamp_decision`]: the job's recorded decision gets `power_reason`;
//! - [`stamp_window`]: the signature's window row carries the current
//!   `power_reason`, cleared again once no hold applies.
use crate::jobs::JobResult;
use arc_policy::learning::{
    power::{PowerHold, PowerHolds},
    Proposal,
};
use rusqlite::{params, Connection};

/// The latest published holds.
pub fn current() -> PowerHolds {
    arc_policy::learning::power::current()
}

/// The window proposal under `holds`: a learned window above
/// `static_window` is the static one while any hold applies.
pub fn cap(window: Proposal<u32>, holds: PowerHolds, static_window: u32) -> Proposal<u32> {
    match window {
        Proposal::Learned { value, .. } if !holds.is_empty() && value > static_window => {
            Proposal::Static
        }
        other => other,
    }
}

/// Record `hold` on the job's newest decision row (the one just written,
/// or the identical transition it repeated).
pub(crate) fn stamp_decision(
    connection: &Connection,
    job_id: &str,
    hold: PowerHold,
) -> JobResult<()> {
    connection.execute(
        "UPDATE policy_decisions SET power_reason=?2 WHERE rowid=
           (SELECT max(rowid) FROM policy_decisions WHERE job_id=?1)",
        params![job_id, hold.as_str()],
    )?;
    Ok(())
}

/// Set the window row's `power_reason` to `hold` (`None` clears it); no
/// write when it already holds that value.
pub(crate) fn stamp_window(
    connection: &Connection,
    signature: &str,
    hold: Option<PowerHold>,
) -> JobResult<()> {
    let reason = hold.map(PowerHold::as_str);
    connection.execute(
        "UPDATE policy_adaptive_windows SET power_reason=?2
         WHERE signature_key=?1 AND power_reason IS NOT ?2",
        params![signature, reason],
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use arc_policy::learning::LearnedEvidence;

    #[test]
    fn a_hold_caps_only_a_grown_learned_window() {
        let learned = |value| Proposal::Learned {
            value,
            evidence: LearnedEvidence::new("TEST|GRADLE|"),
        };
        let battery = PowerHolds::new(true, false, false);
        assert_eq!(cap(learned(3), battery, 2), Proposal::Static);
        assert_eq!(cap(learned(1), battery, 2), learned(1));
        assert_eq!(cap(learned(2), battery, 2), learned(2));
        assert_eq!(cap(learned(3), PowerHolds::NONE, 2), learned(3));
        assert_eq!(cap(Proposal::Static, battery, 2), Proposal::Static);
    }
}
