//! The Meter cadence test seams change only their own cadence.
use crate::meter::policy_for;
use arc_meter::SamplingPolicy;

#[test]
fn meter_cadence_seams_select_only_their_own_cadence() {
    let default = SamplingPolicy::default();
    assert_eq!(policy_for(false, false), default);
    assert_eq!(default.cadence(false, false).interval_ms, 15_000);

    let idle = policy_for(true, false);
    assert_eq!(idle.cadence(false, false).interval_ms, 10_000);
    assert_eq!(idle.cadence(true, false), default.cadence(true, false));
    assert_eq!(idle.cadence(true, true), default.cadence(true, true));

    let active = policy_for(false, true);
    assert_eq!(active.cadence(false, false), default.cadence(false, false));
    assert_eq!(active.cadence(true, false).interval_ms, 1000);
    assert_eq!(active.cadence(true, true), default.cadence(true, true));

    let both = policy_for(true, true);
    assert_eq!(both.cadence(false, false).interval_ms, 10_000);
    assert_eq!(both.cadence(true, false).interval_ms, 1000);
    assert_eq!(both.cadence(true, true), default.cadence(true, true));
}
