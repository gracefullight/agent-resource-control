//! Held for the lifetime of the resident daemon; the desktop bridge reads
//! `plugins.catalogue.v1` only from the holder of this lock.
pub(super) fn names() -> &'static [&'static str] {
    &[arc_ipc::plugins::ADVERTISEMENT]
}
