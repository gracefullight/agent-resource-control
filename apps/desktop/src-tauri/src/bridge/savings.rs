//! Negotiated, bounded savings read through the registered desktop bridge.
use super::{DesktopBridge, Endpoint, READ_DEADLINE};
use crate::{
    dto::Received,
    error::{DesktopError, ErrorCode},
};
use arc_ipc::{
    client::{advertisement, exchange_until, Continuity, ExchangeOptions},
    meter::savings as wire,
    Request,
};
use std::time::Instant;

impl DesktopBridge {
    pub async fn meter_savings_async(&self) -> Result<Received<serde_json::Value>, DesktopError> {
        self.blocking(Self::read_savings).await
    }
    fn read_savings(&self) -> Result<Received<serde_json::Value>, DesktopError> {
        let socket = match &self.0.endpoint {
            Endpoint::System => {
                arc_core::socket_path().map_err(|_| DesktopError::new(ErrorCode::Local))?
            }
            Endpoint::Socket(path) => path.clone(),
        };
        let holder = advertisement::holder(&socket, wire::ADVERTISEMENT)
            .ok_or_else(|| DesktopError::new(ErrorCode::Unsupported))?;
        let continuity = Continuity::default();
        let mut request = Request::new(
            format!("desktop-savings-{}", std::process::id()),
            wire::OPERATION_LATEST,
        );
        request.payload = serde_json::json!({});
        let value = exchange_until(
            &socket,
            &request,
            Instant::now() + READ_DEADLINE,
            &|| self.is_shutdown(),
            &mut false,
            ExchangeOptions {
                continuity: Some(&continuity),
                retry_busy: false,
            },
        )
        .map_err(DesktopError::from)?;
        if continuity.identity().is_none_or(|p| p.pid != holder) {
            return Err(DesktopError::new(ErrorCode::InvalidReply));
        }
        wire::decode_report(&value).map_err(|_| DesktopError::new(ErrorCode::InvalidReply))?;
        self.received(value)
    }
}
