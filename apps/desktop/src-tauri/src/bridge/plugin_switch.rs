//! Lane A: the Plugins view's switch-only control (VND-014; ADR-004),
//! forwarding the one `plugins.switch.v1.set` mutation to a daemon that
//! holds the switch advertisement, and validating the reply against the
//! request before the view sees it. A peer without the advertisement is
//! never queried and the command is `unsupported`. Once the request was
//! sent, any failure to read a committed reply is `uncertain`: the view
//! re-reads the catalogue instead of assuming either value.
use super::{DesktopBridge, Endpoint, READ_DEADLINE};
use crate::{
    dto::Received,
    error::{DesktopError, ErrorCode},
};
use arc_ipc::{
    client::advertisement,
    plugins::switch::{self as wire, PluginSwitchMutation, SetPluginSwitchRequest},
};
use std::time::Instant;

impl DesktopBridge {
    pub async fn plugins_switch_set_async(
        &self,
        request: SetPluginSwitchRequest,
    ) -> Result<Received<PluginSwitchMutation>, DesktopError> {
        if !wire::is_switchable(request.vendor) {
            return Err(DesktopError::new(ErrorCode::InvalidRequest));
        }
        self.blocking(move |bridge| bridge.set_plugin_switch(&request))
            .await
            .map_err(|error| {
                // Busy or cancelled before the permit: nothing was sent.
                if matches!(error.code, ErrorCode::Busy | ErrorCode::Cancelled) {
                    DesktopError::new(ErrorCode::Rejected)
                } else {
                    error
                }
            })
    }
    fn set_plugin_switch(
        &self,
        request: &SetPluginSwitchRequest,
    ) -> Result<Received<PluginSwitchMutation>, DesktopError> {
        if !wire::is_switchable(request.vendor) {
            return Err(DesktopError::new(ErrorCode::InvalidRequest));
        }
        let socket = match &self.0.endpoint {
            Endpoint::System => {
                arc_core::socket_path().map_err(|_| DesktopError::new(ErrorCode::Local))?
            }
            Endpoint::Socket(path) => path.clone(),
        };
        advertisement::holder(&socket, wire::ADVERTISEMENT)
            .ok_or_else(|| DesktopError::new(ErrorCode::Unsupported))?;
        let value = self.session_exchange(
            wire::OPERATION_SET,
            serde_json::json!(request),
            Instant::now() + READ_DEADLINE,
            true,
        )?;
        let mutation = wire::decode_mutation(&value, request)
            .map_err(|_| DesktopError::new(ErrorCode::Uncertain))?;
        // Even a local clock/shutdown failure after COMMIT is ambiguous.
        self.received(mutation)
            .map_err(|_| DesktopError::new(ErrorCode::Uncertain))
    }
}
