//! Advertisement is held for the lifetime of the resident daemon.
pub(super) fn names() -> &'static [&'static str] {
    &[arc_ipc::meter::savings::ADVERTISEMENT]
}
