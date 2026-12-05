//! The daemon holds this lock only while it supports negotiated scheduling.
pub(super) fn names() -> &'static [&'static str] {
    &[arc_ipc::traffic::scheduling::ADVERTISEMENT]
}
