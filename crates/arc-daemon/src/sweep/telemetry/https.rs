//! One HTTPS POST of an event batch: rustls with the ring provider over
//! tokio-rustls, trusting only the CA file the daemon was configured with.
//! The request is a fixed HTTP/1.1 POST with `Connection: close`, so no
//! HTTP client crate is needed; only the status line of the reply is read.
//! The send stops at a committed OFF wherever it is: the post asks its
//! [`Stage`] before it connects, every socket write (handshake, request,
//! flush, close) passes the stage's gate ([`Gated`]), and the whole
//! exchange is raced against [`Stage::cancelled`], so a write or flush the
//! peer has not taken is dropped and nothing more is written after OFF.
use super::stage::{self, Stage};
use rustls::{pki_types::ServerName, ClientConfig, RootCertStore};
use rustls_pki_types::{pem::PemObject, CertificateDer};
use std::{
    future::{poll_fn, Future},
    io,
    path::Path,
    pin::Pin,
    sync::Arc,
    task::{Context, Poll},
    time::Instant,
};
use tokio::{
    io::{AsyncRead, AsyncWrite, ReadBuf},
    net::TcpStream,
};
use tokio_rustls::TlsConnector;

pub(super) const ERROR_ENDPOINT: &str = "TELEMETRY_ENDPOINT_INVALID";
pub(super) const ERROR_CA: &str = "TELEMETRY_CA_INVALID";
pub(super) const ERROR_SEND: &str = "TELEMETRY_SEND_FAILED";
pub(super) const ERROR_REJECTED: &str = "TELEMETRY_REJECTED";
/// `telemetry.enabled` went OFF after the send was staged.
pub(super) const ERROR_CANCELLED: &str = "TELEMETRY_CANCELLED";
const MAX_REPLY_HEAD: usize = 16 * 1024;

/// A parsed `https://host[:port][/base]` endpoint (the Aptabase base URL).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Endpoint {
    pub(super) host: String,
    pub(super) port: u16,
    authority: String,
    pub(super) path: String,
}
impl Endpoint {
    pub(super) fn parse(url: &str) -> Option<Self> {
        let rest = url.strip_prefix("https://")?;
        let (authority, base) = match rest.find('/') {
            Some(at) => (&rest[..at], rest[at..].trim_end_matches('/')),
            None => (rest, ""),
        };
        let (host, port) = if let Some(v6) = authority.strip_prefix('[') {
            let (host, tail) = v6.split_once(']')?;
            (host, tail.strip_prefix(':'))
        } else {
            match authority.split_once(':') {
                Some((host, port)) => (host, Some(port)),
                None => (authority, None),
            }
        };
        let port = match port {
            Some(port) => port.parse().ok().filter(|port| *port != 0)?,
            None => 443,
        };
        let host_ok = !host.is_empty()
            && host.len() <= 253
            && host
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b':'));
        let base_ok = base
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'/' | b'.' | b'-' | b'_'));
        (host_ok && base_ok).then(|| Self {
            host: host.to_owned(),
            port,
            authority: authority.to_owned(),
            path: format!("{base}{}", arc_ipc::sweep::telemetry::EVENTS_PATH),
        })
    }
}

fn client_config(ca_file: &Path) -> Result<ClientConfig, &'static str> {
    let mut roots = RootCertStore::empty();
    for certificate in CertificateDer::pem_file_iter(ca_file).map_err(|_| ERROR_CA)? {
        roots
            .add(certificate.map_err(|_| ERROR_CA)?)
            .map_err(|_| ERROR_CA)?;
    }
    if roots.is_empty() {
        return Err(ERROR_CA);
    }
    Ok(
        ClientConfig::builder_with_provider(Arc::new(rustls::crypto::ring::default_provider()))
            .with_safe_default_protocol_versions()
            .map_err(|_| ERROR_CA)?
            .with_root_certificates(roots)
            .with_no_client_auth(),
    )
}

/// The socket under the TLS layer: every write, flush and shutdown runs
/// only while the stage is live and never concurrently with an OFF.
struct Gated<S> {
    inner: S,
    stage: Stage,
}
impl<S> Gated<S> {
    fn refused<T>() -> Poll<io::Result<T>> {
        Poll::Ready(Err(io::Error::new(
            io::ErrorKind::ConnectionAborted,
            ERROR_CANCELLED,
        )))
    }
}
impl<S: AsyncRead + Unpin> AsyncRead for Gated<S> {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        Pin::new(&mut self.inner).poll_read(cx, buf)
    }
}
impl<S: AsyncWrite + Unpin> AsyncWrite for Gated<S> {
    fn poll_write(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<io::Result<usize>> {
        let this = &mut *self;
        let inner = &mut this.inner;
        this.stage
            .while_live(|| Pin::new(inner).poll_write(cx, buf))
            .unwrap_or_else(Self::refused)
    }
    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        let this = &mut *self;
        let inner = &mut this.inner;
        this.stage
            .while_live(|| Pin::new(inner).poll_flush(cx))
            .unwrap_or_else(Self::refused)
    }
    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        let this = &mut *self;
        let inner = &mut this.inner;
        this.stage
            .while_live(|| Pin::new(inner).poll_shutdown(cx))
            .unwrap_or_else(Self::refused)
    }
}

/// Run `work` until it ends or an OFF commits; any failure after an OFF is
/// reported as the cancellation.
async fn until_off(
    stage: Stage,
    work: impl Future<Output = Result<(), &'static str>>,
) -> Result<(), &'static str> {
    let result = tokio::select! {
        biased;
        () = stage.cancelled() => Err(ERROR_CANCELLED),
        result = work => result,
    };
    match result {
        Err(_) if !stage.live() => Err(ERROR_CANCELLED),
        other => other,
    }
}

/// Write the request, read the reply's status line and close.
async fn transfer<S: AsyncRead + AsyncWrite + Unpin>(
    stream: &mut S,
    request: &[u8],
) -> Result<(), &'static str> {
    write_all(stream, request).await.map_err(|_| ERROR_SEND)?;
    let mut reply = Vec::new();
    let mut chunk = [0u8; 2048];
    while !reply.windows(2).any(|w| w == b"\r\n") && reply.len() < MAX_REPLY_HEAD {
        match read(stream, &mut chunk).await {
            Ok(0) | Err(_) => break,
            Ok(n) => reply.extend_from_slice(&chunk[..n]),
        }
    }
    let _ = poll_fn(|cx| Pin::new(&mut *stream).poll_shutdown(cx)).await;
    match status(&reply) {
        Some(200..=299) => Ok(()),
        Some(_) => Err(ERROR_REJECTED),
        None => Err(ERROR_SEND),
    }
}

async fn write_all<S: AsyncWrite + Unpin>(stream: &mut S, mut bytes: &[u8]) -> io::Result<()> {
    while !bytes.is_empty() {
        let written = poll_fn(|cx| Pin::new(&mut *stream).poll_write(cx, bytes)).await?;
        if written == 0 {
            return Err(io::ErrorKind::WriteZero.into());
        }
        bytes = &bytes[written..];
    }
    poll_fn(|cx| Pin::new(&mut *stream).poll_flush(cx)).await
}

async fn read<S: AsyncRead + Unpin>(stream: &mut S, buffer: &mut [u8]) -> io::Result<usize> {
    poll_fn(|cx| {
        let mut read = ReadBuf::new(buffer);
        Pin::new(&mut *stream)
            .poll_read(cx, &mut read)
            .map_ok(|()| read.filled().len())
    })
    .await
}

/// The status code of an HTTP/1.x status line.
fn status(head: &[u8]) -> Option<u16> {
    let line = head.split(|b| *b == b'\r').next()?;
    let line = std::str::from_utf8(line).ok()?;
    let mut parts = line.split(' ');
    parts.next()?.starts_with("HTTP/1.").then_some(())?;
    parts.next()?.parse().ok()
}

/// POST `body` (a JSON array of events). `Ok` only for a 2xx reply;
/// `ERROR_CANCELLED` when an OFF committed after `stage` was opened; no
/// byte is written after that OFF.
pub(super) async fn post(
    endpoint: &Endpoint,
    ca_file: &Path,
    app_key: Option<&str>,
    body: &[u8],
    stage: Stage,
    deadline: Instant,
) -> Result<(), &'static str> {
    let config = client_config(ca_file)?;
    let name = ServerName::try_from(endpoint.host.clone()).map_err(|_| ERROR_ENDPOINT)?;
    let mut head = format!(
        "POST {} HTTP/1.1\r\nHost: {}\r\nContent-Type: application/json\r\n\
         Content-Length: {}\r\nConnection: close\r\nUser-Agent: arc-daemon/{}\r\n",
        endpoint.path,
        endpoint.authority,
        body.len(),
        env!("CARGO_PKG_VERSION")
    );
    if let Some(key) = app_key {
        head.push_str(&format!("App-Key: {key}\r\n"));
    }
    head.push_str("\r\n");
    let mut request = head.into_bytes();
    request.extend_from_slice(body);
    let exchange = async {
        if !stage.live() {
            return Err(ERROR_CANCELLED);
        }
        stage::connect_started();
        let tcp = TcpStream::connect((endpoint.host.as_str(), endpoint.port))
            .await
            .map_err(|_| ERROR_SEND)?;
        let mut tls = TlsConnector::from(Arc::new(config))
            .connect(name, Gated { inner: tcp, stage })
            .await
            .map_err(|_| ERROR_SEND)?;
        transfer(&mut tls, &request).await
    };
    tokio::time::timeout_at(
        tokio::time::Instant::from_std(deadline),
        until_off(stage, exchange),
    )
    .await
    .map_err(|_| ERROR_SEND)?
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        sync::{Mutex, PoisonError},
        task::Waker,
    };

    /// A peer that takes at most `capacity` bytes until the test drains
    /// them: a write beyond that stays pending, as on a full socket.
    /// Taken bytes, capacity and the waker of a pending write.
    type PeerState = (Vec<u8>, usize, Option<Waker>);
    #[derive(Clone)]
    struct Peer(Arc<Mutex<PeerState>>);
    impl Peer {
        fn new(capacity: usize) -> Self {
            Self(Arc::new(Mutex::new((Vec::new(), capacity, None))))
        }
        fn state(&self) -> std::sync::MutexGuard<'_, PeerState> {
            self.0.lock().unwrap_or_else(PoisonError::into_inner)
        }
        /// A write is waiting for the peer to take bytes.
        fn held(&self) -> bool {
            self.state().2.is_some()
        }
        fn drain(&self) -> Vec<u8> {
            let mut state = self.state();
            if let Some(waker) = state.2.take() {
                waker.wake();
            }
            std::mem::take(&mut state.0)
        }
    }
    impl AsyncRead for Peer {
        fn poll_read(
            self: Pin<&mut Self>,
            _: &mut Context<'_>,
            _: &mut ReadBuf<'_>,
        ) -> Poll<io::Result<()>> {
            Poll::Ready(Ok(()))
        }
    }
    impl AsyncWrite for Peer {
        fn poll_write(
            self: Pin<&mut Self>,
            cx: &mut Context<'_>,
            buf: &[u8],
        ) -> Poll<io::Result<usize>> {
            let mut state = self.state();
            let room = state.1.saturating_sub(state.0.len()).min(buf.len());
            if room == 0 {
                state.2 = Some(cx.waker().clone());
                return Poll::Pending;
            }
            state.0.extend_from_slice(&buf[..room]);
            Poll::Ready(Ok(room))
        }
        fn poll_flush(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<io::Result<()>> {
            Poll::Ready(Ok(()))
        }
        fn poll_shutdown(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<io::Result<()>> {
            Poll::Ready(Ok(()))
        }
    }

    /// AT-SWP-21 item 2, ADR-017 item 5: an OFF committed while a request
    /// write is pending (the peer has taken 64 of 4096 bytes) drops the
    /// post at once; once the peer takes those bytes, nothing more is
    /// written, and a later write on the same stage is refused by the gate.
    #[tokio::test]
    async fn off_during_a_pending_write_writes_nothing_more() {
        let _off = stage::OFF_TESTS.lock().await;
        let peer = Peer::new(64);
        let stage = Stage::open();
        let task = tokio::spawn({
            let peer = peer.clone();
            async move {
                let mut gated = Gated { inner: peer, stage };
                until_off(stage, transfer(&mut gated, &[b'x'; 4096])).await
            }
        });
        let watchdog = Instant::now() + std::time::Duration::from_secs(60);
        while !peer.held() {
            assert!(
                !task.is_finished(),
                "the post ended before its write was held"
            );
            assert!(Instant::now() < watchdog, "watchdog: no pending write");
            tokio::task::yield_now().await;
        }
        assert_eq!(peer.drain(), vec![b'x'; 64], "taken before the OFF");
        stage::switched_off();
        // Until the post ends, or a write it resumed is pending again.
        while !task.is_finished() && !peer.held() {
            assert!(
                Instant::now() < watchdog,
                "watchdog: the post neither ended nor wrote"
            );
            tokio::task::yield_now().await;
        }
        assert!(peer.drain().is_empty(), "nothing written after the OFF");
        assert!(task.is_finished(), "the OFF dropped the pending write");
        assert_eq!(task.await.unwrap(), Err(ERROR_CANCELLED));
        let mut late = Gated {
            inner: peer.clone(),
            stage,
        };
        assert!(write_all(&mut late, b"y").await.is_err());
        assert!(peer.drain().is_empty(), "the gate refuses a later write");
    }

    #[test]
    fn endpoints_are_https_with_a_host_and_an_optional_base() {
        let endpoint = Endpoint::parse("https://127.0.0.1:8443").unwrap();
        assert_eq!(
            (
                endpoint.host.as_str(),
                endpoint.port,
                endpoint.path.as_str()
            ),
            ("127.0.0.1", 8443, "/api/v0/events")
        );
        let endpoint = Endpoint::parse("https://eu.aptabase.com/").unwrap();
        assert_eq!(
            (endpoint.port, endpoint.path.as_str()),
            (443, "/api/v0/events")
        );
        let endpoint = Endpoint::parse("https://[::1]:9/self/host").unwrap();
        assert_eq!(
            (endpoint.host.as_str(), endpoint.path.as_str()),
            ("::1", "/self/host/api/v0/events")
        );
        for bad in [
            "http://127.0.0.1",
            "https://",
            "https://user@host",
            "https://host:0",
            "https://host:x",
            "https://host/a?b=c",
            "https://host\r\nX: y",
        ] {
            assert_eq!(Endpoint::parse(bad), None, "{bad}");
        }
    }

    #[test]
    fn only_a_status_line_is_read() {
        assert_eq!(status(b"HTTP/1.1 200 OK\r\n"), Some(200));
        assert_eq!(status(b"HTTP/1.0 503 Busy\r\n"), Some(503));
        assert_eq!(status(b"SSH-2.0\r\n"), None);
    }
}
