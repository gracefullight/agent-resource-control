//! A loopback HTTPS receiver for the daemon's usage-statistics posts. It
//! serves the committed fixture certificate (issued for 127.0.0.1 by the
//! fixture CA the daemon is configured with), records every TCP accept and
//! every request, and answers with a status the test chooses. It binds
//! only 127.0.0.1 and is stopped and joined on drop on every exit path.
//!
//! In-flight window: [`Receiver::hold`] makes it keep every accepted TCP
//! connection unserved (before the TLS handshake, so before any request
//! byte) until [`Receiver::release`]; `accepted` shows the daemon connected,
//! and `aborted` counts connections that ended before a whole request head
//! arrived, so a test can prove a staged send was dropped, not just late.
#![allow(dead_code)] // Each target uses the subset it needs.
use rustls::{
    pki_types::{pem::PemObject, CertificateDer, PrivateKeyDer},
    ServerConfig, ServerConnection, StreamOwned,
};
use std::{
    io::{Read, Write},
    net::{SocketAddr, TcpListener, TcpStream},
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Condvar, Mutex,
    },
    thread::JoinHandle,
    time::{Duration, Instant},
};

const WATCHDOG: Duration = Duration::from_secs(60);

pub fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!("tests/sweep_telemetry/fixtures/{name}"))
}

#[derive(Debug, Clone)]
pub struct Request {
    pub head: String,
    pub body: Vec<u8>,
}

#[derive(Default)]
struct State {
    accepted: usize,
    aborted: usize,
    hold: bool,
    requests: Vec<Request>,
    reply: u16,
}

pub struct Receiver {
    address: SocketAddr,
    state: Arc<(Mutex<State>, Condvar)>,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

fn server_config() -> Arc<ServerConfig> {
    let certificates = CertificateDer::pem_file_iter(fixture("server.pem"))
        .unwrap()
        .collect::<Result<Vec<_>, _>>()
        .unwrap();
    let key = PrivateKeyDer::from_pem_file(fixture("server.key")).unwrap();
    Arc::new(
        ServerConfig::builder_with_provider(Arc::new(rustls::crypto::ring::default_provider()))
            .with_safe_default_protocol_versions()
            .unwrap()
            .with_no_client_auth()
            .with_single_cert(certificates, key)
            .unwrap(),
    )
}

/// Keep an accepted connection unserved while the test holds the receiver.
fn wait_released(state: &(Mutex<State>, Condvar)) {
    let (lock, wake) = state;
    let deadline = Instant::now() + WATCHDOG;
    let mut state = lock.lock().unwrap();
    while state.hold {
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return; // the test's own waits report the diagnostics
        }
        state = wake.wait_timeout(state, left).unwrap().0;
    }
}

/// `false` when the connection ended before a whole request arrived.
fn serve(stream: TcpStream, config: &Arc<ServerConfig>, state: &(Mutex<State>, Condvar)) -> bool {
    stream.set_read_timeout(Some(WATCHDOG)).unwrap();
    stream.set_write_timeout(Some(WATCHDOG)).unwrap();
    let Ok(connection) = ServerConnection::new(Arc::clone(config)) else {
        return false;
    };
    let mut tls = StreamOwned::new(connection, stream);
    let mut bytes = Vec::new();
    let mut chunk = [0u8; 4096];
    let (head, body_start) = loop {
        if let Some(at) = bytes.windows(4).position(|w| w == b"\r\n\r\n") {
            break (String::from_utf8_lossy(&bytes[..at]).into_owned(), at + 4);
        }
        match tls.read(&mut chunk) {
            Ok(0) | Err(_) => return false,
            Ok(n) => bytes.extend_from_slice(&chunk[..n]),
        }
    };
    let length: usize = head
        .lines()
        .find_map(|line| {
            let (name, value) = line.split_once(':')?;
            name.eq_ignore_ascii_case("content-length")
                .then(|| value.trim().parse().ok())?
        })
        .unwrap_or(0);
    while bytes.len() < body_start + length {
        match tls.read(&mut chunk) {
            Ok(0) | Err(_) => return false,
            Ok(n) => bytes.extend_from_slice(&chunk[..n]),
        }
    }
    let body = bytes[body_start..body_start + length].to_vec();
    let reply = {
        let (lock, wake) = state;
        let mut state = lock.lock().unwrap();
        state.requests.push(Request { head, body });
        wake.notify_all();
        state.reply
    };
    let _ = write!(
        tls,
        "HTTP/1.1 {reply} Fixture\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
    );
    tls.conn.send_close_notify();
    let _ = tls.flush();
    true
}

impl Receiver {
    pub fn start(reply: u16) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let state = Arc::new((
            Mutex::new(State {
                reply,
                ..State::default()
            }),
            Condvar::new(),
        ));
        let stop = Arc::new(AtomicBool::new(false));
        let thread = {
            let (state, stop) = (Arc::clone(&state), Arc::clone(&stop));
            std::thread::spawn(move || {
                let config = server_config();
                for stream in listener.incoming() {
                    if stop.load(Ordering::Acquire) {
                        break;
                    }
                    let Ok(stream) = stream else { continue };
                    state.0.lock().unwrap().accepted += 1;
                    state.1.notify_all();
                    wait_released(&state);
                    if !serve(stream, &config, &state) {
                        state.0.lock().unwrap().aborted += 1;
                        state.1.notify_all();
                    }
                }
            })
        };
        Self {
            address,
            state,
            stop,
            thread: Some(thread),
        }
    }

    /// The configured endpoint: always the loopback address.
    pub fn url(&self) -> String {
        format!("https://{}", self.address)
    }
    pub fn set_reply(&self, status: u16) {
        self.state.0.lock().unwrap().reply = status;
    }
    pub fn accepted(&self) -> usize {
        self.state.0.lock().unwrap().accepted
    }
    /// Connections that ended before a whole request head arrived.
    pub fn aborted(&self) -> usize {
        self.state.0.lock().unwrap().aborted
    }
    /// From now on keep every accepted connection unserved.
    pub fn hold(&self) {
        self.state.0.lock().unwrap().hold = true;
    }
    /// Serve the held connections and every later one.
    pub fn release(&self) {
        // Also called from `drop`, possibly while unwinding: poison-tolerant.
        let mut state = self.state.0.lock().unwrap_or_else(|p| p.into_inner());
        state.hold = false;
        drop(state);
        self.state.1.notify_all();
    }

    /// Wait (observed state, 60 s diagnostic watchdog) until `done` holds.
    pub fn wait_until(&self, what: &str, done: impl Fn(&[Request], usize, usize) -> bool) {
        let (lock, wake) = &*self.state;
        let deadline = Instant::now() + WATCHDOG;
        let mut state = lock.lock().unwrap();
        while !done(&state.requests, state.accepted, state.aborted) {
            let left = deadline.saturating_duration_since(Instant::now());
            assert!(
                !left.is_zero(),
                "receiver watchdog: {what}; {} requests, {} accepts, {} aborted",
                state.requests.len(),
                state.accepted,
                state.aborted
            );
            state = wake.wait_timeout(state, left).unwrap().0;
        }
    }
    pub fn requests(&self) -> Vec<Request> {
        self.state.0.lock().unwrap().requests.clone()
    }

    /// Wait (observed state, 60 s diagnostic watchdog) for `count` requests.
    pub fn wait_requests(&self, count: usize) -> Vec<Request> {
        let (lock, wake) = &*self.state;
        let deadline = Instant::now() + WATCHDOG;
        let mut state = lock.lock().unwrap();
        while state.requests.len() < count {
            let left = deadline.saturating_duration_since(Instant::now());
            assert!(
                !left.is_zero(),
                "receiver watchdog: {} of {count} requests, {} accepts",
                state.requests.len(),
                state.accepted
            );
            state = wake.wait_timeout(state, left).unwrap().0;
        }
        state.requests.clone()
    }
}

impl Drop for Receiver {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        self.release();
        // Wake the blocking accept so the thread sees the stop flag.
        let _ = TcpStream::connect(self.address);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}
