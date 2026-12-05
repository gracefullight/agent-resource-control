//! Reuse the shared standing-advertisement reader for all CLI consumers.
use std::path::Path;

pub(super) fn holder(socket: &Path, advertisement: &str) -> Option<u32> {
    arc_ipc::client::advertisement::holder(socket, advertisement)
}
