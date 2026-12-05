//! Negotiated, bounded plugin catalogue read through the registered desktop
//! bridge (VND-001, AT-PLG-04; DEC-003). The same daemon operation as
//! `arcctl plugins list`; the desktop sends no project root, so project
//! scope is reported `project_scope_not_requested`.
//!
//! One read is one daemon assembly: the request is sent once over a single
//! authenticated [`Session`] bounded by [`PLUGINS_DEADLINE`], never replayed
//! after a short per-attempt timeout, so a slow but healthy assembly does not
//! run each documented version query twice.
use super::{DesktopBridge, Endpoint};
use crate::{
    dto::Received,
    error::{DesktopError, ErrorCode},
};
use arc_ipc::{
    client::{advertisement, Continuity, Failure, Session},
    plugins as wire, Request,
};
use std::time::{Duration, Instant};

/// The daemon bounds assembly at 20 s; allow it and the reply.
const PLUGINS_DEADLINE: Duration = Duration::from_secs(25);

impl DesktopBridge {
    /// `catalogue_info` asks for `plugins.catalogue.info.v1` (VND-011). It
    /// is sent only to a daemon holding that advertisement; an older daemon
    /// receives the default request and its reply carries no information.
    pub async fn plugins_list_async(
        &self,
        catalogue_info: bool,
    ) -> Result<Received<serde_json::Value>, DesktopError> {
        self.blocking(move |bridge| bridge.read_plugins(catalogue_info))
            .await
    }
    fn read_plugins(
        &self,
        catalogue_info: bool,
    ) -> Result<Received<serde_json::Value>, DesktopError> {
        let socket = match &self.0.endpoint {
            Endpoint::System => {
                arc_core::socket_path().map_err(|_| DesktopError::new(ErrorCode::Local))?
            }
            Endpoint::Socket(path) => path.clone(),
        };
        let holder = advertisement::holder(&socket, wire::ADVERTISEMENT)
            .ok_or_else(|| DesktopError::new(ErrorCode::Unsupported))?;
        let catalogue_info = catalogue_info
            && advertisement::holder(&socket, wire::info::ADVERTISEMENT) == Some(holder);
        let continuity = Continuity::default();
        let mut request = Request::new(
            format!("desktop-plugins-{}", std::process::id()),
            wire::OPERATION_LIST,
        );
        request.payload = serde_json::json!(wire::CatalogueRequest {
            project_root: None,
            catalogue_info: catalogue_info.then_some(true),
        });
        let cancelled = || self.is_shutdown();
        let mut session = Session::connect_until(
            &socket,
            Instant::now() + PLUGINS_DEADLINE,
            &cancelled,
            Some(&continuity),
        )
        .map_err(DesktopError::from)?;
        let value = session
            .exchange(&request, &cancelled)
            // The holder advertised the catalogue, so a refusal is a
            // rejection, as it has always been reported, not an older peer.
            .map_err(|failure| match failure {
                Failure::Unsupported => DesktopError::new(ErrorCode::Rejected),
                failure => DesktopError::from(failure),
            })?;
        if continuity.identity().is_none_or(|p| p.pid != holder) {
            return Err(DesktopError::new(ErrorCode::InvalidReply));
        }
        wire::decode_report(&value).map_err(|_| DesktopError::new(ErrorCode::InvalidReply))?;
        self.received(value)
    }
}
