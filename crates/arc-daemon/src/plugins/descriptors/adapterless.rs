//! Test support: the eight vendors ARC had no adapter for before the
//! phase-2 adapter lanes, and a descriptor with its adapter stripped.
//! Resolution tests use it so they stay true whichever of the eight has
//! since gained an adapter (`vendors/<vendor>.rs`).
use super::descriptor;
use arc_ipc::plugins::{AdapterDescriptor, VendorId};

pub(crate) const VENDORS: [VendorId; 8] = [
    VendorId::Antigravity,
    VendorId::GrokBuild,
    VendorId::Kiro,
    VendorId::QwenCode,
    VendorId::DeepseekHarness,
    VendorId::Pi,
    VendorId::CommandCode,
    VendorId::Opencode,
];

/// The vendor's descriptor as it would be with no ARC adapter: no adapter
/// version and no tested host range. Capabilities and event paths are kept.
pub(crate) fn without_adapter(vendor: VendorId) -> AdapterDescriptor {
    let mut stripped = descriptor(vendor);
    stripped.adapter_version = None;
    stripped.supported_host_versions = None;
    stripped
}
