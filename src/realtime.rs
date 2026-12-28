//! Desktop WebSocket transport for Sol's realtime push layer.
//!
//! A background worker owns the socket (blocking tungstenite over TCP/TLS), reconnects with
//! exponential backoff, and hands JSON events to the UI thread through a channel + Rune waker.
//! When the socket is unavailable, or realtime is disabled with `SOL_REALTIME_DISABLED=1`, all
//! existing HTTP polling paths remain in use as the fallback.

use std::collections::VecDeque;
use std::net::{TcpStream, ToSocketAddrs};
use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use rune::Waker;
use serde_json::{Value, json};
use tungstenite::client::IntoClientRequest;

use crate::app::State;
use crate::sync;
use tungstenite::protocol::WebSocketConfig;
use tungstenite::stream::MaybeTlsStream;
use tungstenite::{Error as WsError, Message, WebSocket};

const CONNECT_TIMEOUT: Duration = Duration::from_secs(8);
const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(8);
const IDLE_TIMEOUT: Duration = Duration::from_secs(55);
const PING_EVERY: Duration = Duration::from_secs(15);
const MAX_WS_MESSAGE: usize = 2 * 1024 * 1024;
const POLL_SLEEP: Duration = Duration::from_millis(18);

pub const FEATURE_FLAG_ENV: &str = "SOL_REALTIME_DISABLED";
const SYNC_REALTIME_INTERVAL_SECONDS: f64 = 120.0;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct PageKey {
    pub owner_user_id: i64,
    pub page_id: String,
}

#[derive(Debug)]
pub enum RealtimeCommand {
    SetPage(Option<PageKey>),
    Collab {
        request_id: u64,
        key: PageKey,
        payload: Value,
    },
}

#[derive(Debug)]
pub enum RealtimeEvent {
    Connected,
    Disconnected { reason: String, unauthorized: bool },
    Message(Value),
}

/// UI-side handle for the realtime worker.
pub struct RealtimeUi {
    pub connected: bool,
    pub last_error: Option<String>,
    pub unauthorized: bool,
    auth_key: String,
    tx: Option<Sender<RealtimeCommand>>,
    rx: Option<Receiver<RealtimeEvent>>,
    requested_page: Option<PageKey>,
}

impl Default for RealtimeUi {
    fn default() -> Self {
        Self::new()
    }
}

impl RealtimeUi {
    pub fn new() -> Self {
        Self {
            connected: false,
            last_error: None,
            unauthorized: false,
            auth_key: String::new(),
            tx: None,
            rx: None,
            requested_page: None,
        }
    }

    pub fn feature_enabled() -> bool {
        !matches!(
            std::env::var(FEATURE_FLAG_ENV)
                .ok()
                .as_deref()
                .map(str::trim),
            Some("1") | Some("true") | Some("TRUE") | Some("yes") | Some("on")
        )
    }

    /// Stops the worker and clears connection state (used on sign-out / session expiry).
    pub fn stop(&mut self) {
        self.tx = None;
        self.rx = None;
        self.connected = false;
        self.last_error = None;
        self.unauthorized = false;
        self.auth_key.clear();
        self.requested_page = None;
    }

    /// Keeps the worker pointed at the active page (collaboration or open comments).
    pub fn set_page(&mut self, page: Option<PageKey>) {
        if self.requested_page == page {
            return;
        }
        self.requested_page = page.clone();
        if let Some(tx) = &self.tx {
            let _ = tx.send(RealtimeCommand::SetPage(page));
        }
    }

    /// Queues one collaborative poll over the socket. Returns false when disconnected so the
    /// caller can immediately fall back to the HTTP poll.
    pub fn send_collab(&self, request_id: u64, key: PageKey, payload: Value) -> bool {
        if !self.connected {
            return false;
        }
        let Some(tx) = &self.tx else {
            return false;
        };
        tx.send(RealtimeCommand::Collab {
            request_id,
            key,
            payload,
        })
        .is_ok()
    }

    /// Ensures a worker exists for the current account/base URL/token, restarting it when any of
    /// those change (for example after a token refresh).
    pub fn ensure(
        &mut self,
        base_url: &str,
        token: &str,
        device_id: &str,
        enabled: bool,
        waker: Option<Waker>,
    ) {
        if !enabled {
            if self.tx.is_some() || self.connected || self.last_error.is_some() {
                let page = self.requested_page.clone();
                self.stop();
                self.requested_page = page;
            }
            return;
        }
        let key = format!("{base_url}\n{token}\n{device_id}");
        if self.auth_key == key && self.tx.is_some() && self.rx.is_some() {
            return;
        }
        self.tx = None;
        self.rx = None;
        self.connected = false;
        self.last_error = None;
        self.unauthorized = false;
        self.auth_key = key;
        let (tx, rx) = spawn_worker(
            base_url.to_string(),
            token.to_string(),
            device_id.to_string(),
            waker,
            self.requested_page.clone(),
        );
        self.tx = Some(tx);
        self.rx = Some(rx);
    }

    /// Drains worker events into the UI state. Connection state is updated here so callers only
    /// need to react to the returned events.
    pub fn drain(&mut self) -> Vec<RealtimeEvent> {
        let mut events = Vec::new();
        let mut lost = false;
        if let Some(rx) = &self.rx {
            loop {
                match rx.try_recv() {
                    Ok(event) => {
                        match &event {
                            RealtimeEvent::Connected => {
                                self.connected = true;
                                self.last_error = None;
                                self.unauthorized = false;
                            }
                            RealtimeEvent::Disconnected {
                                reason,
                                unauthorized,
                            } => {
                                self.connected = false;
                                self.last_error = Some(reason.clone());
                                self.unauthorized = *unauthorized;
                            }
                            RealtimeEvent::Message(_) => {}
                        }
                        events.push(event);
                    }
                    Err(TryRecvError::Empty) => break,
                    Err(TryRecvError::Disconnected) => {
                        lost = true;
                        break;
                    }
                }
            }
        }
        if lost {
            let was_connected = self.connected;
            self.rx = None;
            self.tx = None;
            self.auth_key.clear();
            self.connected = false;
            if was_connected {
                events.push(RealtimeEvent::Disconnected {
                    reason: "Live updates stopped unexpectedly.".into(),
                    unauthorized: false,
                });
            }
        }
        events
    }
}

fn spawn_worker(
    base_url: String,
    token: String,
    device_id: String,
    waker: Option<Waker>,
    initial_page: Option<PageKey>,
) -> (Sender<RealtimeCommand>, Receiver<RealtimeEvent>) {
    let (cmd_tx, cmd_rx) = mpsc::channel();
    let (event_tx, event_rx) = mpsc::channel();
    let _ = std::thread::Builder::new()
        .name("sol-realtime".into())
        .spawn(move || {
            let mut worker = Worker {
                base_url,
                token,
                device_id,
                waker,
                commands: cmd_rx,
                events: event_tx,
                desired_page: initial_page,
                subscribed_page: None,
            };
            worker.run();
        });
    (cmd_tx, event_rx)
}

struct Worker {
    base_url: String,
    token: String,
    device_id: String,
    waker: Option<Waker>,
    commands: Receiver<RealtimeCommand>,
    events: Sender<RealtimeEvent>,
    desired_page: Option<PageKey>,
    subscribed_page: Option<PageKey>,
}

enum SessionEnd {
    Stop,
    Closed,
    Timeout,
    Network(String),
}

enum ConnectError {
    Unauthorized(String),
    Other(String),
}

impl Worker {
    fn emit(&self, event: RealtimeEvent) -> bool {
        let sent = self.events.send(event).is_ok();
        if sent {
            let waker = self.waker.clone();
            if let Some(wake) = waker {
                wake();
            }
        }
        sent
    }

    /// Applies commands while disconnected: page selection is remembered and collab requests get
    /// an immediate unavailable error so the UI falls back to HTTP without waiting for a timeout.
    fn handle_disconnected_command(&mut self, command: RealtimeCommand) -> bool {
        match command {
            RealtimeCommand::SetPage(page) => {
                self.desired_page = page;
                true
            }
            RealtimeCommand::Collab { request_id, .. } => {
                let _ = self.emit(RealtimeEvent::Message(json!({
                    "type": "collab_error",
                    "request_id": request_id,
                    "status": 0,
                    "message": "Live updates are unavailable.",
                })));
                true
            }
        }
    }

    fn drain_disconnected_commands(&mut self) -> bool {
        loop {
            match self.commands.try_recv() {
                Ok(command) => {
                    if !self.handle_disconnected_command(command) {
                        return false;
                    }
                }
                Err(TryRecvError::Empty) => return true,
                Err(TryRecvError::Disconnected) => return false,
            }
        }
    }

    fn run(&mut self) {
        let mut attempt = 0u32;
        loop {
            if !self.drain_disconnected_commands() {
                return;
            }
            let mut unauthorized = false;
            match connect_socket(&self.base_url, &self.token, &self.device_id) {
                Ok(mut socket) => {
                    attempt = 0;
                    if !self.emit(RealtimeEvent::Connected) {
                        return;
                    }
                    self.subscribed_page = None;
                    let end = self.session_loop(&mut socket);
                    self.subscribed_page = None;
                    match end {
                        SessionEnd::Stop => return,
                        SessionEnd::Closed => {
                            if !self.emit(RealtimeEvent::Disconnected {
                                reason: "Live connection was closed.".into(),
                                unauthorized: false,
                            }) {
                                return;
                            }
                        }
                        SessionEnd::Timeout => {
                            if !self.emit(RealtimeEvent::Disconnected {
                                reason: "Live connection timed out.".into(),
                                unauthorized: false,
                            }) {
                                return;
                            }
                        }
                        SessionEnd::Network(message) => {
                            if !self.emit(RealtimeEvent::Disconnected {
                                reason: message,
                                unauthorized: false,
                            }) {
                                return;
                            }
                        }
                    }
                }
                Err(ConnectError::Unauthorized(message)) => {
                    unauthorized = true;
                    if !self.emit(RealtimeEvent::Disconnected {
                        reason: message,
                        unauthorized: true,
                    }) {
                        return;
                    }
                }
                Err(ConnectError::Other(message)) => {
                    if !self.emit(RealtimeEvent::Disconnected {
                        reason: message,
                        unauthorized: false,
                    }) {
                        return;
                    }
                }
            }
            attempt = attempt.saturating_add(1);
            let base = if unauthorized {
                Duration::from_secs(30)
            } else {
                let exponent = attempt.saturating_sub(1).min(5);
                Duration::from_secs(1u64 << exponent).min(Duration::from_secs(30))
            };
            if !self.wait_before_reconnect(base) {
                return;
            }
        }
    }

    fn wait_before_reconnect(&mut self, base: Duration) -> bool {
        // Deterministic jitter derived from the system clock avoids synchronized reconnect storms.
        let jitter_ms = (now_ms() as u64).wrapping_mul(2_654_435_761) % 400;
        let delay =
            base + Duration::from_millis(jitter_ms % (base.as_millis().max(1) as u64 / 5 + 1));
        let deadline = Instant::now() + delay;
        loop {
            if !self.drain_disconnected_commands() {
                return false;
            }
            let now = Instant::now();
            if now >= deadline {
                return true;
            }
            std::thread::sleep((deadline - now).min(Duration::from_millis(50)));
        }
    }

    fn session_loop(&mut self, socket: &mut WebSocket<MaybeTlsStream<TcpStream>>) -> SessionEnd {
        let mut outgoing: VecDeque<String> = VecDeque::new();
        let mut flushing = false;
        let mut last_inbound = Instant::now();
        let mut last_ping = Instant::now();
        self.queue_subscription(&mut outgoing);

        loop {
            loop {
                match self.commands.try_recv() {
                    Ok(RealtimeCommand::SetPage(page)) => {
                        if self.desired_page != page {
                            self.desired_page = page;
                            if let Some(old) = self.subscribed_page.take() {
                                outgoing.push_back(
                                    json!({
                                        "type": "unsubscribe_page",
                                        "owner_user_id": old.owner_user_id,
                                        "page_id": old.page_id,
                                    })
                                    .to_string(),
                                );
                            }
                            self.queue_subscription(&mut outgoing);
                        }
                    }
                    Ok(RealtimeCommand::Collab {
                        request_id,
                        key,
                        payload,
                    }) => {
                        outgoing.push_back(
                            json!({
                                "type": "collab",
                                "request_id": request_id,
                                "owner_user_id": key.owner_user_id,
                                "page_id": key.page_id,
                                "payload": payload,
                            })
                            .to_string(),
                        );
                    }
                    Err(TryRecvError::Empty) => break,
                    Err(TryRecvError::Disconnected) => return SessionEnd::Stop,
                }
            }

            if last_ping.elapsed() >= PING_EVERY {
                last_ping = Instant::now();
                outgoing.push_back(json!({"type": "ping", "ts": now_ms()}).to_string());
            }

            // Flush pending writes / queued messages. WouldBlock is normal on a nonblocking socket.
            if flushing {
                match socket.flush() {
                    Ok(()) => flushing = false,
                    Err(WsError::Io(error)) if error.kind() == std::io::ErrorKind::WouldBlock => {}
                    Err(WsError::ConnectionClosed | WsError::AlreadyClosed) => {
                        return SessionEnd::Closed;
                    }
                    Err(error) => {
                        return SessionEnd::Network(format!(
                            "Live connection write failed: {error}"
                        ));
                    }
                }
            }
            while !flushing {
                let Some(text) = outgoing.pop_front() else {
                    break;
                };
                match socket.write(Message::Text(text.into())) {
                    Ok(()) => {}
                    Err(WsError::Io(error)) if error.kind() == std::io::ErrorKind::WouldBlock => {
                        flushing = true;
                        break;
                    }
                    Err(WsError::ConnectionClosed | WsError::AlreadyClosed) => {
                        return SessionEnd::Closed;
                    }
                    Err(error) => {
                        return SessionEnd::Network(format!(
                            "Live connection write failed: {error}"
                        ));
                    }
                }
                match socket.flush() {
                    Ok(()) => {}
                    Err(WsError::Io(error)) if error.kind() == std::io::ErrorKind::WouldBlock => {
                        flushing = true;
                    }
                    Err(WsError::ConnectionClosed | WsError::AlreadyClosed) => {
                        return SessionEnd::Closed;
                    }
                    Err(error) => {
                        return SessionEnd::Network(format!(
                            "Live connection write failed: {error}"
                        ));
                    }
                }
            }

            match socket.read() {
                Ok(Message::Text(text)) => {
                    last_inbound = Instant::now();
                    if let Ok(value) = serde_json::from_str::<Value>(&text) {
                        match value.get("type").and_then(Value::as_str) {
                            Some("ping") => {
                                outgoing.push_back(
                                    json!({
                                        "type": "pong",
                                        "ts": value.get("ts").cloned().unwrap_or(Value::Null),
                                    })
                                    .to_string(),
                                );
                            }
                            Some("pong") | Some("hello") => {}
                            _ => {
                                if !self.emit(RealtimeEvent::Message(value)) {
                                    return SessionEnd::Stop;
                                }
                            }
                        }
                    }
                }
                Ok(Message::Binary(_)) => {
                    last_inbound = Instant::now();
                }
                Ok(Message::Ping(_)) | Ok(Message::Pong(_)) => {
                    last_inbound = Instant::now();
                }
                Ok(Message::Close(_)) => return SessionEnd::Closed,
                Ok(Message::Frame(_)) => {}
                Err(WsError::Io(error)) if error.kind() == std::io::ErrorKind::WouldBlock => {}
                Err(WsError::Io(error)) if error.kind() == std::io::ErrorKind::Interrupted => {}
                Err(WsError::ConnectionClosed | WsError::AlreadyClosed) => {
                    return SessionEnd::Closed;
                }
                Err(error) => return SessionEnd::Network(format!("Live connection lost: {error}")),
            }

            if last_inbound.elapsed() >= IDLE_TIMEOUT {
                return SessionEnd::Timeout;
            }
            if outgoing.is_empty() && !flushing {
                std::thread::sleep(POLL_SLEEP);
            }
        }
    }

    fn queue_subscription(&mut self, outgoing: &mut VecDeque<String>) {
        if let Some(page) = self.desired_page.clone() {
            self.subscribed_page = Some(page.clone());
            outgoing.push_back(
                json!({
                    "type": "subscribe_page",
                    "owner_user_id": page.owner_user_id,
                    "page_id": page.page_id,
                })
                .to_string(),
            );
        }
    }
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as i64)
        .unwrap_or(0)
}

pub fn websocket_url(base_url: &str, device_id: &str) -> Result<url::Url, String> {
    let mut url =
        url::Url::parse(base_url.trim()).map_err(|_| "The backend URL is invalid.".to_string())?;
    let secure = match url.scheme() {
        "https" | "wss" => true,
        "http" | "ws" => false,
        _ => return Err("The backend URL must use http(s) or ws(s).".into()),
    };
    url.set_scheme(if secure { "wss" } else { "ws" })
        .map_err(|_| "The backend URL is invalid.".to_string())?;
    let base_path = url.path().trim_end_matches('/');
    let path = if base_path.is_empty() {
        "/api/ws".to_string()
    } else {
        format!("{base_path}/api/ws")
    };
    url.set_path(&path);
    url.set_query(None);
    url.set_fragment(None);
    url.query_pairs_mut().append_pair("device_id", device_id);
    Ok(url)
}

fn connect_socket(
    base_url: &str,
    token: &str,
    device_id: &str,
) -> Result<WebSocket<MaybeTlsStream<TcpStream>>, ConnectError> {
    let url = websocket_url(base_url, device_id).map_err(ConnectError::Other)?;
    let secure = url.scheme() == "wss";
    let host = url
        .host_str()
        .map(|host| host.trim_start_matches('[').trim_end_matches(']'))
        .ok_or_else(|| ConnectError::Other("The backend URL has no host.".into()))?;
    let port = url.port().unwrap_or(if secure { 443 } else { 80 });
    let addresses: Vec<_> = (host, port)
        .to_socket_addrs()
        .map_err(|error| ConnectError::Other(format!("Couldn't resolve the sync server: {error}")))?
        .collect();
    let mut stream = None;
    let mut last_error = None;
    for address in addresses {
        match TcpStream::connect_timeout(&address, CONNECT_TIMEOUT) {
            Ok(connected) => {
                stream = Some(connected);
                break;
            }
            Err(error) => last_error = Some(error),
        }
    }
    let stream = stream.ok_or_else(|| {
        ConnectError::Other(match last_error {
            Some(error) => format!("Couldn't reach the sync server: {error}"),
            None => "The sync server address did not resolve.".into(),
        })
    })?;
    let _ = stream.set_nodelay(true);
    let _ = stream.set_read_timeout(Some(HANDSHAKE_TIMEOUT));
    let _ = stream.set_write_timeout(Some(HANDSHAKE_TIMEOUT));

    let mut request = url
        .as_str()
        .into_client_request()
        .map_err(|error| ConnectError::Other(format!("Couldn't prepare live updates: {error}")))?;
    request.headers_mut().insert(
        "Authorization",
        format!("Bearer {token}")
            .parse()
            .map_err(|_| ConnectError::Other("The session token is invalid.".into()))?,
    );
    request.headers_mut().insert(
        "User-Agent",
        format!("Sol/{} (realtime)", crate::updater::CURRENT_VERSION)
            .parse()
            .map_err(|_| ConnectError::Other("Couldn't prepare live updates.".into()))?,
    );
    let config = WebSocketConfig::default()
        .max_message_size(Some(MAX_WS_MESSAGE))
        .max_frame_size(Some(MAX_WS_MESSAGE))
        .write_buffer_size(64 * 1024)
        .max_write_buffer_size(MAX_WS_MESSAGE + 256 * 1024);
    let (mut socket, _response) =
        tungstenite::client_tls_with_config(request, stream, Some(config), None).map_err(
            |error| match error {
                tungstenite::HandshakeError::Failure(WsError::Http(response)) => {
                    let status = response.status();
                    if status == 401 || status == 403 {
                        ConnectError::Unauthorized(
                            "Your session expired. Sign in again to keep syncing.".into(),
                        )
                    } else if status == 503 {
                        ConnectError::Other("Live updates are disabled on this server.".into())
                    } else {
                        ConnectError::Other(format!(
                            "Live updates failed to connect (HTTP {status})."
                        ))
                    }
                }
                tungstenite::HandshakeError::Failure(error) => {
                    ConnectError::Other(format!("Live updates failed to connect: {error}"))
                }
                tungstenite::HandshakeError::Interrupted(_) => {
                    ConnectError::Other("Live updates failed to connect.".into())
                }
            },
        )?;
    let tcp = underlying_socket(&mut socket);
    let _ = tcp.set_read_timeout(None);
    let _ = tcp.set_write_timeout(None);
    tcp.set_nonblocking(true)
        .map_err(|error| ConnectError::Other(format!("Couldn't start live updates: {error}")))?;
    Ok(socket)
}

#[cfg(target_os = "windows")]
fn underlying_socket(socket: &mut WebSocket<MaybeTlsStream<TcpStream>>) -> &mut TcpStream {
    match socket.get_mut() {
        MaybeTlsStream::Plain(stream) => stream,
        MaybeTlsStream::NativeTls(stream) => stream.get_mut(),
        _ => unreachable!("TLS backend does not match the Windows build"),
    }
}

#[cfg(not(target_os = "windows"))]
fn underlying_socket(socket: &mut WebSocket<MaybeTlsStream<TcpStream>>) -> &mut TcpStream {
    match socket.get_mut() {
        MaybeTlsStream::Plain(stream) => stream,
        MaybeTlsStream::Rustls(stream) => &mut stream.sock,
        _ => unreachable!("TLS backend does not match the non-Windows build"),
    }
}

impl State {
    /// Full-sync cadence: slower while the socket is healthy, normal cadence as fallback.
    pub(crate) fn sync_interval_seconds(&self) -> f64 {
        if self.realtime.connected {
            SYNC_REALTIME_INTERVAL_SECONDS
        } else {
            sync::SYNC_INTERVAL_SECONDS
        }
    }

    /// One realtime tick: keep the worker configured, keep the page subscription current, then
    /// apply pushed events. Wakes the UI through the worker's Rune waker in the background.
    pub(crate) fn poll_realtime(&mut self, clock: f64, now: i64) -> bool {
        let signed_in = self.sync.data.signed_in();
        let enabled =
            self.realtime() && signed_in && self.sync.auto_sync && RealtimeUi::feature_enabled();
        let auth = if enabled {
            self.sync.data.session.as_ref().map(|session| {
                (
                    self.sync_base_url(),
                    session.token.clone(),
                    self.sync.data.device_id.clone(),
                )
            })
        } else {
            None
        };
        match auth {
            Some((base_url, token, device_id)) => {
                self.realtime
                    .ensure(&base_url, &token, &device_id, true, self.waker.clone());
            }
            None => {
                self.realtime.ensure("", "", "", false, None);
                return false;
            }
        }

        let page = self.realtime_page_key();
        self.realtime.set_page(page);

        let events = self.realtime.drain();
        let mut changed = false;
        for event in events {
            match event {
                RealtimeEvent::Connected => {
                    if self.realtime_connected(clock) {
                        changed = true;
                    }
                }
                RealtimeEvent::Disconnected { .. } => {
                    if self.realtime_disconnected(clock) {
                        changed = true;
                    }
                }
                RealtimeEvent::Message(value) => {
                    if self.handle_realtime_message(&value, clock, now) {
                        changed = true;
                    }
                }
            }
        }
        changed
    }

    fn realtime_connected(&mut self, clock: f64) -> bool {
        self.force_collab_refresh(clock);
        if !self.shared.workspace_loading {
            self.refresh_shared_workspace();
        }
        self.realtime_social_connected(clock);
        if self.sync.auto_sync && self.sync.data.signed_in() && self.sync.rx.is_none() {
            self.start_sync(false);
        }
        if self.sync.data.signed_in() {
            let cap = clock + self.sync_interval_seconds();
            self.shared.next_workspace_fetch = Some(
                self.shared
                    .next_workspace_fetch
                    .map_or(cap, |due| due.min(cap)),
            );
        }
        true
    }

    fn realtime_disconnected(&mut self, clock: f64) -> bool {
        self.realtime_collab_disconnected(clock);
        self.realtime_social_disconnected(clock);
        if self.sync.auto_sync && self.sync.data.signed_in() {
            let cap = clock + sync::SYNC_INTERVAL_SECONDS;
            self.sync.next_sync_at = Some(self.sync.next_sync_at.map_or(cap, |due| due.min(cap)));
        }
        true
    }

    fn handle_realtime_message(&mut self, value: &Value, clock: f64, now: i64) -> bool {
        match value.get("type").and_then(Value::as_str) {
            Some("collab" | "collab_page" | "collab_error") => {
                self.handle_realtime_collab(value, clock, now)
            }
            Some("notifications_changed") => self.realtime_notifications_changed(clock),
            Some("workspace_changed") => {
                self.refresh_shared_workspace();
                self.force_collab_refresh(clock);
                true
            }
            Some("comments_changed") => {
                let Some(owner) = value.get("owner_user_id").and_then(Value::as_i64) else {
                    return false;
                };
                let Some(page_id) = value.get("page_id").and_then(Value::as_str) else {
                    return false;
                };
                self.realtime_comments_changed(clock, owner, page_id)
            }
            Some("page_changed") => {
                let Some(owner) = value.get("owner_user_id").and_then(Value::as_i64) else {
                    return false;
                };
                let Some(page_id) = value.get("page_id").and_then(Value::as_str) else {
                    return false;
                };
                if self.shared.collab.as_ref().is_some_and(|session| {
                    session.key.owner_user_id == owner && session.key.page_id == page_id
                }) {
                    self.force_collab_refresh(clock);
                    true
                } else {
                    false
                }
            }
            Some("sync_available") => {
                if self.sync.auto_sync && self.sync.data.signed_in() && self.sync.rx.is_none() {
                    self.start_sync(false);
                    true
                } else {
                    false
                }
            }
            Some("signed_out" | "hello" | "pong" | "subscribed_page" | "page_error" | "error")
            | None => false,
            Some(_) => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn backend_http_and_https_become_ws_urls_with_device_id() {
        let url = websocket_url("https://sol.example.com/", "dev 1").unwrap();
        assert_eq!(url.scheme(), "wss");
        assert_eq!(url.host_str(), Some("sol.example.com"));
        assert_eq!(url.path(), "/api/ws");
        assert_eq!(url.query(), Some("device_id=dev+1"));

        let local = websocket_url("http://127.0.0.1:8000", "abc").unwrap();
        assert_eq!(local.scheme(), "ws");
        assert_eq!(local.as_str(), "ws://127.0.0.1:8000/api/ws?device_id=abc");

        let prefixed = websocket_url("https://example.com/sol/", "d").unwrap();
        assert_eq!(prefixed.path(), "/sol/api/ws");
    }

    #[test]
    fn invalid_backend_scheme_is_rejected() {
        assert!(websocket_url("ftp://example.com", "d").is_err());
        assert!(websocket_url("not a url", "d").is_err());
    }

    #[test]
    fn worker_connects_subscribes_and_receives_collab_updates() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let server = std::thread::spawn(move || {
            let (stream, _) = listener.accept().unwrap();
            let _ = stream.set_read_timeout(Some(Duration::from_millis(50)));
            let _ = stream.set_write_timeout(Some(Duration::from_secs(2)));
            let mut socket = tungstenite::accept(stream).unwrap();
            let mut saw_subscribe = false;
            let mut saw_collab = false;
            let deadline = Instant::now() + Duration::from_secs(5);
            while Instant::now() < deadline && !(saw_subscribe && saw_collab) {
                match socket.read() {
                    Ok(Message::Text(text)) => {
                        let value: Value = serde_json::from_str(&text).unwrap();
                        match value.get("type").and_then(Value::as_str) {
                            Some("subscribe_page") => {
                                assert_eq!(value["owner_user_id"], 7);
                                assert_eq!(value["page_id"], "page-1");
                                saw_subscribe = true;
                                let _ = socket.send(Message::Text(
                                    json!({"type": "subscribed_page", "owner_user_id": 7, "page_id": "page-1"})
                                        .to_string()
                                        .into(),
                                ));
                            }
                            Some("collab") => {
                                saw_collab = true;
                                let request_id = value["request_id"].as_u64().unwrap();
                                let _ = socket.send(Message::Text(
                                    json!({
                                        "type": "collab",
                                        "request_id": request_id,
                                        "owner_user_id": 7,
                                        "page_id": "page-1",
                                        "poll": {
                                            "available": true,
                                            "page": {
                                                "page_id": "page-1",
                                                "owner_user_id": 7,
                                                "title": "Live title",
                                                "body": "Body",
                                                "rev": 2,
                                                "updated_ms": 123,
                                                "can_delete": false,
                                                "can_edit": true,
                                                "permission": "edit"
                                            },
                                            "presence": [],
                                            "conflict_title": false,
                                            "conflict_body": false
                                        }
                                    })
                                    .to_string()
                                    .into(),
                                ));
                            }
                            _ => {}
                        }
                    }
                    Ok(Message::Ping(payload)) => {
                        let _ = socket.send(Message::Pong(payload));
                    }
                    Ok(Message::Close(_)) => break,
                    Ok(_) => {}
                    Err(WsError::Io(error))
                        if matches!(
                            error.kind(),
                            std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                        ) => {}
                    Err(_) => break,
                }
            }
            assert!(saw_subscribe, "worker never subscribed to the active page");
            assert!(saw_collab, "worker never sent the collaborative poll");
        });

        let mut ui = RealtimeUi::new();
        ui.ensure(
            &format!("http://127.0.0.1:{}", address.port()),
            "test-token",
            "test-device",
            true,
            None,
        );
        let key = PageKey {
            owner_user_id: 7,
            page_id: "page-1".into(),
        };
        ui.set_page(Some(key.clone()));

        let deadline = Instant::now() + Duration::from_secs(5);
        let mut connected = false;
        let mut sent = false;
        let mut collab_poll: Option<Value> = None;
        while Instant::now() < deadline && collab_poll.is_none() {
            for event in ui.drain() {
                match event {
                    RealtimeEvent::Connected => connected = true,
                    RealtimeEvent::Disconnected { reason, .. } => {
                        panic!("unexpected disconnect: {reason}")
                    }
                    RealtimeEvent::Message(value) => {
                        if value.get("type").and_then(Value::as_str) == Some("collab") {
                            collab_poll = Some(value);
                        }
                    }
                }
            }
            if connected && !sent {
                assert!(ui.send_collab(
                    7,
                    key.clone(),
                    json!({"owner_user_id": 7, "device_id": "test-device"}),
                ));
                sent = true;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(connected, "worker never reported Connected");
        assert!(ui.connected);
        let poll = collab_poll.expect("worker did not deliver the collab response");
        assert_eq!(poll["request_id"], 7);
        assert_eq!(poll["poll"]["page"]["title"], "Live title");
        ui.stop();
        assert!(!ui.connected);
        server.join().expect("server thread");
    }

    #[test]
    fn worker_reconnects_after_the_server_drops_the_socket() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let server = std::thread::spawn(move || {
            let (stream, _) = listener.accept().unwrap();
            let first = tungstenite::accept(stream).unwrap();
            drop(first);

            let (stream, _) = listener.accept().unwrap();
            let _ = stream.set_read_timeout(Some(Duration::from_millis(50)));
            let mut second = tungstenite::accept(stream).unwrap();
            let deadline = Instant::now() + Duration::from_secs(5);
            while Instant::now() < deadline {
                match second.read() {
                    Ok(Message::Close(_)) => break,
                    Ok(_) => {}
                    Err(WsError::Io(error))
                        if matches!(
                            error.kind(),
                            std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                        ) => {}
                    Err(_) => break,
                }
            }
        });

        let mut ui = RealtimeUi::new();
        ui.ensure(
            &format!("http://127.0.0.1:{}", address.port()),
            "test-token",
            "test-device",
            true,
            None,
        );
        let deadline = Instant::now() + Duration::from_secs(6);
        let mut connects = 0u32;
        let mut disconnects = 0u32;
        while Instant::now() < deadline && !(connects >= 2 && disconnects >= 1) {
            for event in ui.drain() {
                match event {
                    RealtimeEvent::Connected => connects += 1,
                    RealtimeEvent::Disconnected { .. } => disconnects += 1,
                    RealtimeEvent::Message(_) => {}
                }
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        ui.stop();
        server.join().expect("server thread");
        assert!(disconnects >= 1, "worker never noticed the dropped socket");
        assert!(connects >= 2, "worker did not reconnect after the drop");
    }

    fn state_with_live_collab() -> (State, u64, PageKey) {
        let mut state = State::demo();
        state.sync.data.device_id = "device-me".into();
        state.sync.data.session = Some(sync::Session {
            token: "token".into(),
            expires_at: String::new(),
            user: sync::AccountProfile {
                id: 7,
                name: "Me".into(),
                email: "me@example.com".into(),
                avatar_url: None,
            },
        });
        let note = state
            .store
            .notes
            .iter()
            .find(|note| !note.is_trashed())
            .cloned()
            .expect("seeded note");
        let note_id = note.id;
        let key = PageKey {
            owner_user_id: 7,
            page_id: "22222222-2222-4222-8222-222222222222".into(),
        };
        state.selected_note = Some(note_id);
        state.note_preview = false;
        state.shared.collab = Some(crate::sharing::CollabSession {
            key: crate::sharing::SharedKey {
                owner_user_id: key.owner_user_id,
                page_id: key.page_id.clone(),
            },
            owner_name: "Me".into(),
            owner_email: "me@example.com".into(),
            local_note: Some(note_id),
            shared_via_group: false,
            can_delete: true,
            can_edit: true,
            permission: "edit".into(),
            rev: 1,
            title_base: note.title.clone(),
            body_base: note.body.clone(),
            opened_title: note.title.clone(),
            opened_body: note.body.clone(),
            presence: Vec::new(),
            status: crate::sharing::CollabStatus::Connecting,
            error: None,
            last_activity_clock: 0.0,
            last_title_seen: note.title.clone(),
            last_body_seen: note.body.clone(),
            last_field: None,
            needs_base: false,
            in_flight: true,
            next_poll_at: 0.75,
            generation: 1,
            rx: None,
            pending_ws: Some((5, 0.0)),
            force_http_once: false,
        });
        (state, note_id, key)
    }

    fn collab_page(key: &PageKey, title: &str, body: &str, rev: i64) -> Value {
        json!({
            "page_id": key.page_id,
            "owner_user_id": key.owner_user_id,
            "title": title,
            "body": body,
            "rev": rev,
            "updated_ms": rev * 1000,
            "can_delete": true,
            "can_edit": true,
            "permission": "edit"
        })
    }

    #[test]
    fn direct_collab_response_applies_remote_text_and_filters_own_presence() {
        let (mut state, note_id, key) = state_with_live_collab();
        let response = json!({
            "type": "collab",
            "request_id": 5,
            "owner_user_id": key.owner_user_id,
            "page_id": key.page_id,
            "poll": {
                "available": true,
                "page": collab_page(&key, "Remote title", "Remote body", 2),
                "presence": [
                    {
                        "user_id": 7,
                        "name": "Me",
                        "email": "me@example.com",
                        "device_id": "device-me",
                        "field": "body",
                        "typing": true,
                        "cursor": 3,
                        "selection_end": 3
                    },
                    {
                        "user_id": 9,
                        "name": "Other",
                        "email": "other@example.com",
                        "device_id": "device-other",
                        "field": "body",
                        "typing": false,
                        "cursor": 0,
                        "selection_end": 0
                    }
                ],
                "conflict_title": false,
                "conflict_body": false
            }
        });
        assert!(state.handle_realtime_collab(&response, 1.0, 1_000));
        let draft = state.note_drafts.get(&note_id).unwrap();
        assert_eq!(draft.title.text, "Remote title");
        assert_eq!(draft.body.text, "Remote body");
        let session = state.shared.collab.as_ref().unwrap();
        assert_eq!(session.rev, 2);
        assert_eq!(session.status, crate::sharing::CollabStatus::Live);
        assert!(session.pending_ws.is_none());
        assert!(!session.in_flight);
        assert_eq!(session.presence.len(), 1);
        assert_eq!(session.presence[0].device_id, "device-other");
    }

    #[test]
    fn pushed_page_updates_apply_immediately_and_stale_updates_are_ignored() {
        let (mut state, note_id, key) = state_with_live_collab();
        let update = json!({
            "type": "collab_page",
            "owner_user_id": key.owner_user_id,
            "page_id": key.page_id,
            "page": collab_page(&key, "Third title", "Third body", 3),
        });
        assert!(state.handle_realtime_collab(&update, 1.0, 2_000));
        let draft = state.note_drafts.get(&note_id).unwrap();
        assert_eq!(draft.title.text, "Third title");
        assert_eq!(draft.body.text, "Third body");

        // A delayed snapshot with an older rev must not roll the page back.
        let stale = json!({
            "type": "collab_page",
            "owner_user_id": key.owner_user_id,
            "page_id": key.page_id,
            "page": collab_page(&key, "Old", "Old body", 2),
        });
        assert!(!state.handle_realtime_collab(&stale, 1.0, 2_050));
        assert_eq!(
            state.note_drafts.get(&note_id).unwrap().body.text,
            "Third body"
        );

        // A late direct response for an older poll also keeps the newer text.
        {
            let session = state.shared.collab.as_mut().unwrap();
            session.rev = 5;
            session.pending_ws = Some((6, 1.0));
            session.in_flight = true;
        }
        let older_reply = json!({
            "type": "collab",
            "request_id": 6,
            "owner_user_id": key.owner_user_id,
            "page_id": key.page_id,
            "poll": {
                "available": true,
                "page": collab_page(&key, "Old direct", "Old direct body", 4),
                "presence": [],
                "conflict_title": false,
                "conflict_body": false
            }
        });
        assert!(state.handle_realtime_collab(&older_reply, 1.0, 2_100));
        assert_eq!(
            state.note_drafts.get(&note_id).unwrap().body.text,
            "Third body"
        );
        let session = state.shared.collab.as_ref().unwrap();
        assert!(session.pending_ws.is_none());
        assert!(!session.in_flight);
    }

    #[test]
    fn pushed_page_snapshots_do_not_overwrite_my_permission() {
        let (mut state, note_id, key) = state_with_live_collab();
        {
            let session = state.shared.collab.as_mut().unwrap();
            session.can_delete = false;
            session.can_edit = true;
            session.permission = "edit".into();
        }
        // Another viewer (an owner with delete permission) polls and broadcasts their snapshot.
        let update = json!({
            "type": "collab_page",
            "owner_user_id": key.owner_user_id,
            "page_id": key.page_id,
            "page": collab_page(&key, "Owner title", "Owner body", 2),
        });
        assert!(state.handle_realtime_collab(&update, 1.0, 1_000));
        assert_eq!(
            state.note_drafts.get(&note_id).unwrap().body.text,
            "Owner body"
        );
        let session = state.shared.collab.as_ref().unwrap();
        assert_eq!(session.rev, 2);
        assert!(session.can_edit);
        assert!(!session.can_delete);
        assert_eq!(session.permission, "edit");
        assert!(!state.shared_page_can_delete());

        // A direct response to our own poll is still allowed to update our permission.
        state.shared.collab.as_mut().unwrap().pending_ws = Some((6, 1.0));
        state.shared.collab.as_mut().unwrap().in_flight = true;
        let direct = json!({
            "type": "collab",
            "request_id": 6,
            "owner_user_id": key.owner_user_id,
            "page_id": key.page_id,
            "poll": {
                "available": true,
                "page": {
                    "page_id": key.page_id,
                    "owner_user_id": key.owner_user_id,
                    "title": "Owner title",
                    "body": "Owner body",
                    "rev": 3,
                    "updated_ms": 3000,
                    "can_delete": true,
                    "can_edit": true,
                    "permission": "delete"
                },
                "presence": [],
                "conflict_title": false,
                "conflict_body": false
            }
        });
        assert!(state.handle_realtime_collab(&direct, 1.0, 2_000));
        let session = state.shared.collab.as_ref().unwrap();
        assert!(session.can_delete);
        assert_eq!(session.permission, "delete");
    }

    #[test]
    fn disconnect_and_collab_errors_fallback_to_http() {
        let (mut state, _note_id, _key) = state_with_live_collab();
        state.realtime.connected = true;
        assert_eq!(state.sync_interval_seconds(), 120.0);
        state.realtime_collab_disconnected(4.0);
        let session = state.shared.collab.as_ref().unwrap();
        assert!(session.pending_ws.is_none());
        assert!(!session.in_flight);
        assert_eq!(session.status, crate::sharing::CollabStatus::Reconnecting);
        assert!(session.next_poll_at <= 4.0);

        state.realtime.connected = false;
        assert_eq!(state.sync_interval_seconds(), 30.0);
        state.realtime.connected = true;
        {
            let session = state.shared.collab.as_mut().unwrap();
            session.status = crate::sharing::CollabStatus::Connecting;
            session.pending_ws = Some((9, 5.0));
            session.in_flight = true;
            session.next_poll_at = 5.75;
        }
        let unavailable = json!({
            "type": "collab_error",
            "request_id": 9,
            "status": 0,
            "message": "Live updates are unavailable."
        });
        assert!(state.handle_realtime_collab(&unavailable, 5.1, 2_200));
        let session = state.shared.collab.as_ref().unwrap();
        assert!(session.pending_ws.is_none());
        assert!(!session.in_flight);
        assert!(session.force_http_once);
        assert!(session.next_poll_at <= 5.1);
    }

    #[test]
    fn realtime_notifications_refresh_and_fallback_timers() {
        let mut state = State::demo();
        state.sync.data.session = Some(sync::Session {
            token: "token".into(),
            expires_at: String::new(),
            user: sync::AccountProfile {
                id: 7,
                name: "Me".into(),
                email: "me@example.com".into(),
                avatar_url: None,
            },
        });
        state.sync.auto_sync = true;
        state.social.notifications_loading = true;
        state.realtime.connected = true;
        assert!(state.realtime_notifications_changed(10.0));
        assert!(state.social.notifications_dirty);
        assert_eq!(state.social.next_notifications_refresh, Some(130.0));
        state.realtime.connected = false;
        state.realtime_social_disconnected(11.0);
        assert_eq!(state.social.next_notifications_refresh, Some(26.0));
    }
}
