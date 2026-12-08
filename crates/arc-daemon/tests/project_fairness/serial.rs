//! The daemon lock, after this binary's daemon-independent preparation.

/// Test time: the first `Sandbox::new` ran the offline CLI build check and
/// the interface-library compile while holding the daemon lock. Both are
/// daemon-independent and once per binary, so every locked scenario now waits
/// here first and neither overlaps one. A failed preparation fails no
/// unrelated scenario: the scenarios that use it reach it again and report it.
pub fn serial() -> super::coordination::Serial {
    static PREPARED: std::sync::Once = std::sync::Once::new();
    PREPARED.call_once(|| {
        let _ = std::panic::catch_unwind(|| {
            super::journey::binary("arcctl");
            let f = super::Fixture::new();
            drop(super::Sandbox::new(&f));
        });
    });
    super::coordination::serial()
}
