use crate::engine::valid_label;
use crate::runner::{Mail, Simulation};
use crate::{Account, Service};
use futures_util::{SinkExt, StreamExt};
use std::future::Future;
use std::io;
use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Poll};
use std::time::Duration;
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{mpsc, oneshot, Semaphore};
use tokio::task::JoinSet;
use tokio::time::{timeout, timeout_at, Instant};
use tokio_tungstenite::{
    accept_hdr_async_with_config,
    tungstenite::{
        handshake::server::{
            ErrorResponse, Request as UpgradeRequest, Response as UpgradeResponse,
        },
        protocol::WebSocketConfig,
        Message,
    },
    WebSocketStream,
};
use tor_protocol::*;

const IO_TIMEOUT: Duration = Duration::from_secs(5);
/// Written frames collect in Tungstenite's buffer up to this size, so a batch
/// reaches the socket in few writes; every batch ends with a flush.
const WRITE_BUFFER_BYTES: usize = 64 * 1024;

// The connection owns its TCP close policy, including task cancellation.
struct TransportSocket {
    stream: TcpStream,
    graceful: bool,
}

impl TransportSocket {
    fn new(stream: TcpStream) -> io::Result<Self> {
        // Publish small interactive responses without Nagle's batching delay.
        // A failure rejects this connection rather than silently changing policy.
        stream.set_nodelay(true)?;
        Ok(Self {
            stream,
            graceful: false,
        })
    }

    /// Closing gracefully delivers buffered output before EOF.
    fn preserve_output_on_drop(&mut self) {
        self.graceful = true;
    }

    /// Closing resets the peer and discards unsent output (the default).
    fn reset_on_drop(&mut self) {
        self.graceful = false;
    }
}

impl Drop for TransportSocket {
    fn drop(&mut self) {
        if !self.graceful {
            // Discard stale kernel output as well as the WebSocket write buffer.
            // Drop cannot report a socket-option failure; closing still releases
            // ownership if the OS refuses this best-effort reset.
            let _ = self.stream.set_zero_linger();
        }
    }
}

impl AsyncRead for TransportSocket {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        Pin::new(&mut self.stream).poll_read(cx, buf)
    }
}

impl AsyncWrite for TransportSocket {
    fn poll_write(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<io::Result<usize>> {
        Pin::new(&mut self.stream).poll_write(cx, buf)
    }
    fn poll_write_vectored(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        bufs: &[io::IoSlice<'_>],
    ) -> Poll<io::Result<usize>> {
        Pin::new(&mut self.stream).poll_write_vectored(cx, bufs)
    }
    fn is_write_vectored(&self) -> bool {
        self.stream.is_write_vectored()
    }
    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.stream).poll_flush(cx)
    }
    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.stream).poll_shutdown(cx)
    }
}

/// Most queued frames written together before one flush. Bursts of ordered
/// updates then share system calls; a lone frame is still flushed at once.
const MAX_BATCH: usize = 32;

/// Frames written to the socket and not yet flushed. Field order matters on
/// cancellation: the socket's write buffer is destroyed before the in-flight
/// frames release their byte leases.
struct Output<S> {
    socket: WebSocketStream<S>,
    in_flight: Vec<crate::outbound::Frame>,
}

impl<S: AsyncRead + AsyncWrite + Unpin> Output<S> {
    fn new(socket: WebSocketStream<S>) -> Self {
        Self {
            socket,
            in_flight: Vec::new(),
        }
    }

    async fn drain(&mut self, messages: &mut crate::outbound::Receiver) -> Result<(), ()> {
        // Final output shares one deadline, rather than renewing it for every
        // queued message. Failure leaves the in-flight leases owned by Output.
        timeout(IO_TIMEOUT, async {
            while let Ok(frame) = messages.try_recv_frame() {
                self.send_batch(frame, messages).await?;
            }
            Ok(())
        })
        .await
        .map_err(|_| ())?
    }

    /// Write `first` and any frames already queued behind it, then flush once.
    /// Returns the acknowledged request IDs, in order, once all are flushed.
    async fn send_batch(
        &mut self,
        first: crate::outbound::Frame,
        messages: &mut crate::outbound::Receiver,
    ) -> Result<Vec<String>, ()> {
        // One write deadline covers the batch: a slow reader cannot renew the
        // time it retains admitted leases by draining slowly.
        let deadline = Instant::now() + IO_TIMEOUT;
        let mut next = Some(first);
        while let Some(frame) = next.take() {
            self.write(frame, deadline).await?;
            if self.in_flight.len() < MAX_BATCH {
                next = messages.try_recv_frame().ok();
            }
        }
        self.flush(deadline).await
    }

    /// Write and flush one logical frame, under one write deadline.
    #[cfg(test)]
    async fn send_frame(&mut self, frame: crate::outbound::Frame) -> Result<Vec<String>, ()> {
        let deadline = Instant::now() + IO_TIMEOUT;
        self.write(frame, deadline).await?;
        self.flush(deadline).await
    }

    /// Write every part of one logical frame. The frame is retained before any
    /// byte is written, so a failed or canceled write keeps its whole lease.
    async fn write(&mut self, frame: crate::outbound::Frame, deadline: Instant) -> Result<(), ()> {
        self.in_flight.push(frame);
        loop {
            let frame = self.in_flight.last_mut().expect("retained frame");
            let text = std::mem::take(&mut frame.text);
            if !matches!(
                timeout_at(deadline, self.socket.feed(Message::Text(text.into()))).await,
                Ok(Ok(()))
            ) {
                return Err(());
            }
            let frame = self.in_flight.last_mut().expect("retained frame");
            match frame.following.pop_front() {
                Some(text) => frame.text = text,
                None => return Ok(()),
            }
        }
    }

    /// Flush written frames. Only then does the write buffer stop owning their
    /// bytes, and their leases are released.
    async fn flush(&mut self, deadline: Instant) -> Result<Vec<String>, ()> {
        if !matches!(timeout_at(deadline, self.socket.flush()).await, Ok(Ok(()))) {
            return Err(());
        }
        Ok(self
            .in_flight
            .drain(..)
            .filter_map(|mut frame| frame.ack_id.take())
            .collect())
    }
}

/// Native clients authenticate over a loopback-only WebSocket listener.
/// Remote deployments and browser origins are deliberately not enabled yet.
/// Returns the service once shut down and flushed.
pub async fn serve(
    listener: TcpListener,
    simulation: Simulation,
    accounts: Vec<Account>,
    shutdown: impl Future<Output = ()> + Send,
) -> io::Result<Service> {
    if !listener.local_addr()?.ip().is_loopback() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Only loopback listeners are supported",
        ));
    }
    if accounts.is_empty()
        || accounts
            .iter()
            .any(|a| !valid_label(&a.user) || a.token.is_empty())
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Invalid account configuration",
        ));
    }
    for (index, account) in accounts.iter().enumerate() {
        if accounts[..index]
            .iter()
            .any(|prior| prior.token == account.token)
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "Duplicate authentication token",
            ));
        }
    }
    let accounts = Arc::new(accounts);
    // Sockets, including unauthenticated handshakes. Clients beyond the output
    // pool's attachment limit still get an explicit refusal from the session.
    let capacity = Arc::new(Semaphore::new(crate::outbound::MAX_CONNECTIONS));
    let mut tasks = JoinSet::new();
    let Simulation {
        mail,
        thread,
        diagnostics,
    } = simulation;
    let timing = diagnostics.filter(|_| std::env::var_os("TOR_TIMING_DIAGNOSTICS").is_some());
    tokio::pin!(shutdown);
    let result = loop {
        tokio::select! {
            biased;
            _ = &mut shutdown => break Ok(()),
            accepted = listener.accept() => {
                let (socket, _) = match accepted { Ok(value) => value, Err(error) => break Err(error) };
                if let Ok(permit) = capacity.clone().try_acquire_owned() {
                    let mail = mail.clone();
                    let accounts = accounts.clone();
                    let timing = timing.clone();
                    tasks.spawn(async move {
                        let _permit = permit;
                        connection(socket, mail, accounts, timing).await;
                    });
                }
            }
            _ = tasks.join_next(), if !tasks.is_empty() => {}
        }
    };
    let (reply, stopped) = oneshot::channel();
    let handle = if mail.send(Mail::Shutdown(reply)).await.is_ok() {
        stopped.await.ok().flatten()
    } else {
        None
    };
    tasks.abort_all();
    while tasks.join_next().await.is_some() {}
    drop(mail);
    let service = tokio::task::spawn_blocking(move || thread.join())
        .await
        .map_err(io::Error::other)?
        .map_err(|_| io::Error::other("the simulation thread panicked"))?;
    if let Some(handle) = handle {
        tokio::task::spawn_blocking(move || handle.flush())
            .await
            .map_err(io::Error::other)?
            .map_err(io::Error::other)?;
    }
    result.map(|()| service)
}

type Socket = WebSocketStream<TransportSocket>;

async fn connection(
    socket: TcpStream,
    mail: mpsc::Sender<Mail>,
    accounts: Arc<Vec<Account>>,
    timing: Option<crate::diagnostics::Diagnostics>,
) {
    let Some(mut socket) = upgrade(socket).await else {
        return;
    };
    let mut client = match authenticate(&mut socket, &mail, &accounts).await {
        Ok(client) => client,
        Err(Some((code, message))) => {
            if send_error(&mut socket, code, &message).await {
                socket.get_mut().preserve_output_on_drop();
            }
            return;
        }
        Err(None) => return,
    };
    let mut output = Output::new(socket);
    let graceful = exchange(&mut output, &mut client, &mail, timing.as_ref()).await;
    drop(client.messages);
    let _ = mail.send(Mail::Disconnect(client.id)).await;
    if graceful
        && matches!(
            timeout(IO_TIMEOUT, output.socket.close(None)).await,
            Ok(Ok(()))
        )
    {
        output.socket.get_mut().preserve_output_on_drop();
    }
    // A failed send can leave its bytes in Tungstenite's write buffer. Keep the
    // leases until that buffer is gone, including close errors and timeouts.
    drop(output);
}

/// Configure the socket and complete the WebSocket upgrade.
async fn upgrade(socket: TcpStream) -> Option<Socket> {
    let config = WebSocketConfig::default()
        .write_buffer_size(WRITE_BUFFER_BYTES)
        .max_write_buffer_size(MAX_RESPONSE_BYTES + 64 * 1024)
        .max_message_size(Some(MAX_REQUEST_BYTES))
        .max_frame_size(Some(MAX_REQUEST_BYTES));
    // Socket configuration failure closes this peer only.
    let mut socket = TransportSocket::new(socket).ok()?;
    // HTTP upgrade rejection may carry a response. Only an upgraded protocol
    // connection owns the abort-on-failure policy.
    socket.preserve_output_on_drop();
    let upgrade = accept_hdr_async_with_config(socket, native_origin, Some(config));
    let Ok(Ok(mut socket)) = timeout(IO_TIMEOUT, upgrade).await else {
        return None;
    };
    socket.get_mut().reset_on_drop();
    Some(socket)
}

/// Read the hello, authenticate it and attach a session client. An error
/// carries the explanation to send, if the peer should get one.
async fn authenticate(
    socket: &mut Socket,
    mail: &mpsc::Sender<Mail>,
    accounts: &[Account],
) -> Result<crate::session::Connection, Option<(ErrorCode, String)>> {
    let Ok(Some(Ok(Message::Text(text)))) = timeout(IO_TIMEOUT, socket.next()).await else {
        return Err(None);
    };
    let (account, frontend) = match decode_request(&text) {
        Ok(ClientMessage::Hello {
            protocol,
            token,
            frontend,
        }) if protocol == PROTOCOL_VERSION => accounts
            .iter()
            .find(|account| account.token == token)
            .map(|account| (account, frontend))
            .ok_or((ErrorCode::Unauthorized, "Authentication failed".into()))?,
        Ok(ClientMessage::Hello { .. }) => {
            return Err(Some((
                ErrorCode::VersionMismatch,
                "Unsupported protocol version".into(),
            )))
        }
        _ => {
            return Err(Some((
                ErrorCode::InvalidRequest,
                "Expected a hello message".into(),
            )))
        }
    };
    let (reply, answer) = oneshot::channel();
    let connect = Mail::Connect {
        account: account.clone(),
        frontend,
        reply,
    };
    mail.send(connect).await.map_err(|_| None)?;
    answer
        .await
        .map_err(|_| None)?
        .map_err(|error| Some((error.code, error.message)))
}

/// Exchange messages until either side ends the connection. True when the
/// connection should close gracefully, delivering what was written.
async fn exchange<S: AsyncRead + AsyncWrite + Unpin>(
    output: &mut Output<S>,
    client: &mut crate::session::Connection,
    mail: &mpsc::Sender<Mail>,
    timing: Option<&crate::diagnostics::Diagnostics>,
) -> bool {
    loop {
        tokio::select! {
            biased;
            _ = client.close.changed() => {
                // A semantic detach carries a final explanation. Resource
                // failures instead discard obsolete output immediately.
                return *client.close.borrow() == Some(crate::session::DisconnectMode::Drain)
                    && output.drain(&mut client.messages).await.is_ok();
            },
            outgoing = client.messages.recv_frame() => {
                let Some(frame) = outgoing else { return false; };
                let started = timing.map(|_| std::time::Instant::now());
                let Ok(acknowledged) = output.send_batch(frame, &mut client.messages).await else {
                    return false;
                };
                if let (Some(started), Some(timing)) = (started, timing) {
                    let elapsed = started.elapsed().as_secs_f64() * 1000.;
                    for request_id in &acknowledged {
                        timing.timing("server_ack_sent", client.id, request_id, 0., elapsed);
                    }
                }
            }
            incoming = output.socket.next() => match incoming {
                Some(Ok(Message::Text(text))) => match decode_request(&text) {
                    Ok(ClientMessage::Request { request_id, request }) => {
                        let timing = timing.map(|diagnostics| crate::diagnostics::RequestTiming {
                            started: std::time::Instant::now(),
                            diagnostics: diagnostics.clone(),
                        });
                        let request = Mail::Request { client: client.id, request_id, request, timing };
                        if mail.send(request).await.is_err() {
                            return false;
                        }
                    }
                    _ => {
                        return send_error(&mut output.socket, ErrorCode::InvalidRequest, "Invalid request message").await;
                    }
                },
                // Tungstenite queues the pong; flushing sends it.
                Some(Ok(Message::Ping(_))) => {
                    if !matches!(timeout(IO_TIMEOUT, output.socket.flush()).await, Ok(Ok(()))) {
                        return false;
                    }
                }
                Some(Ok(Message::Pong(_))) => {}
                Some(Ok(Message::Close(_))) => return true,
                _ => return false,
            },
        }
    }
}

// Tungstenite's handshake callback requires this concrete (unboxed) error type.
#[allow(clippy::result_large_err)]
fn native_origin(
    request: &UpgradeRequest,
    response: UpgradeResponse,
) -> Result<UpgradeResponse, ErrorResponse> {
    if request.headers().contains_key("origin") {
        Err(tokio_tungstenite::tungstenite::http::Response::builder()
            .status(403)
            .body(Some("Native clients only".into()))
            .expect("valid response"))
    } else {
        Ok(response)
    }
}

async fn send_error<S: AsyncRead + AsyncWrite + Unpin>(
    socket: &mut WebSocketStream<S>,
    code: ErrorCode,
    message: &str,
) -> bool {
    let response = ServerMessage::Error {
        scope: tor_protocol::ErrorScope::Transport {},
        request_id: None,
        code,
        message: message.into(),
    };
    let Ok(text) = encode_bounded_json(&response, MAX_RESPONSE_BYTES) else {
        return false;
    };
    matches!(
        timeout(IO_TIMEOUT, socket.send(Message::Text(text.into()))).await,
        Ok(Ok(()))
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::pin::Pin;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::task::{Context, Poll};
    use tokio::io::ReadBuf;
    use tokio_tungstenite::tungstenite::protocol::Role;

    async fn tcp_pair() -> (TransportSocket, TcpStream) {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let peer = TcpStream::connect(listener.local_addr().unwrap())
            .await
            .unwrap();
        let (stream, _) = listener.accept().await.unwrap();
        (TransportSocket::new(stream).unwrap(), peer)
    }

    #[tokio::test]
    async fn accepted_connection_disables_nagle() {
        let (socket, _peer) = tcp_pair().await;
        assert!(socket.stream.nodelay().unwrap());
    }

    async fn read_closed_peer(peer: &mut TcpStream) -> (io::Result<usize>, Vec<u8>) {
        use tokio::io::AsyncReadExt;
        let mut bytes = Vec::new();
        let result = timeout(Duration::from_secs(2), peer.read_to_end(&mut bytes))
            .await
            .unwrap();
        (result, bytes)
    }

    #[tokio::test]
    async fn abandoned_connection_resets_peer_instead_of_graceful_eof() {
        use tokio::io::AsyncWriteExt;
        let (mut socket, mut peer) = tcp_pair().await;
        socket.write_all(b"unfinished output").await.unwrap();
        drop(socket);
        let (result, _) = read_closed_peer(&mut peer).await;
        assert!(
            result.is_err(),
            "an abandoned connection must signal failure, got {result:?}"
        );
    }

    #[tokio::test]
    async fn cancelled_connection_resets_peer() {
        let (socket, mut peer) = tcp_pair().await;
        let (ready, started) = oneshot::channel();
        let task = tokio::spawn(async move {
            let _socket = socket;
            ready.send(()).unwrap();
            std::future::pending::<()>().await;
        });
        started.await.unwrap();
        task.abort();
        assert!(task.await.unwrap_err().is_cancelled());
        let (result, _) = read_closed_peer(&mut peer).await;
        assert!(
            result.is_err(),
            "cancelled connection must reset its peer, got {result:?}"
        );
    }

    #[tokio::test]
    async fn completed_connection_delivers_output_before_graceful_eof() {
        use tokio::io::AsyncWriteExt;
        let (mut socket, mut peer) = tcp_pair().await;
        socket.write_all(b"completed output").await.unwrap();
        socket.preserve_output_on_drop();
        drop(socket);
        let (result, bytes) = read_closed_peer(&mut peer).await;
        assert!(
            result.is_ok(),
            "completed connection must finish gracefully: {result:?}"
        );
        assert_eq!(bytes, b"completed output");
    }

    struct Blocked {
        pool: Arc<crate::outbound::Pool>,
        destroyed_while_charged: Arc<AtomicBool>,
        entered: Arc<tokio::sync::Notify>,
        fail: bool,
        writes_before_block: usize,
    }

    impl Drop for Blocked {
        fn drop(&mut self) {
            self.destroyed_while_charged
                .store(self.pool.available_bytes() == 0, Ordering::SeqCst);
        }
    }

    impl AsyncRead for Blocked {
        fn poll_read(
            self: Pin<&mut Self>,
            _: &mut Context<'_>,
            _: &mut ReadBuf<'_>,
        ) -> Poll<io::Result<()>> {
            Poll::Pending
        }
    }

    impl AsyncWrite for Blocked {
        fn poll_write(
            mut self: Pin<&mut Self>,
            _: &mut Context<'_>,
            bytes: &[u8],
        ) -> Poll<io::Result<usize>> {
            if self.writes_before_block > 0 {
                self.writes_before_block -= 1;
                return Poll::Ready(Ok(bytes.len()));
            }
            self.entered.notify_one();
            if self.fail {
                Poll::Ready(Err(io::ErrorKind::BrokenPipe.into()))
            } else {
                Poll::Pending
            }
        }
        fn poll_flush(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<io::Result<()>> {
            Poll::Ready(Ok(()))
        }
        fn poll_shutdown(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<io::Result<()>> {
            Poll::Pending
        }
    }

    async fn blocked(
        fail: bool,
    ) -> (
        Output<Blocked>,
        crate::outbound::Frame,
        Arc<crate::outbound::Pool>,
        Arc<AtomicBool>,
        Arc<tokio::sync::Notify>,
    ) {
        let message = ServerMessage::Ack {
            context: ReplyContext {
                snapshot: tor_protocol::SnapshotId("fixture".into()),
                input: InputContext {
                    stream: StreamContext {
                        stream: StreamId("transport-test".into()),
                        epoch: 0,
                    },
                    readiness_revision: 0,
                },
                actor: ActorId(1),
                branch: BranchId("transport-test".into()),
                cursor: StreamCursor {
                    sequence: 0,
                    tick: 0,
                },
                revision: 0,
            },
            request_id: "inflight".into(),
            receipt: tor_protocol::RequestReceipt::Immediate {
                actor: tor_protocol::ActorId(1),
                branch: tor_protocol::BranchId("transport-test".into()),
                entry_id: None,
            },
        };
        let bytes = serde_json::to_vec(&message).unwrap().len();
        let pool = Arc::new(crate::outbound::Pool::new(crate::OutboundLimits {
            frame_bytes: bytes,
            client_bytes: bytes,
            total_bytes: bytes,
        }));
        let (sender, mut receiver) = pool.channel(16).unwrap();
        sender.try_send(message).unwrap();
        let frame = receiver.try_recv_frame().unwrap();
        let destroyed = Arc::new(AtomicBool::new(false));
        let entered = Arc::new(tokio::sync::Notify::new());
        let stream = Blocked {
            pool: pool.clone(),
            destroyed_while_charged: destroyed.clone(),
            entered: entered.clone(),
            fail,
            writes_before_block: 0,
        };
        let socket = WebSocketStream::from_raw_socket(
            stream,
            Role::Server,
            Some(WebSocketConfig::default().write_buffer_size(0)),
        )
        .await;
        (Output::new(socket), frame, pool, destroyed, entered)
    }

    #[tokio::test]
    async fn failed_and_canceled_writes_keep_charge_until_socket_destruction() {
        for fail in [false, true] {
            let (mut output, frame, pool, destroyed, _) = blocked(fail).await;
            let total = pool.available_bytes() + frame.text.len();
            let result = timeout(Duration::from_millis(10), output.send_frame(frame)).await;
            if fail {
                assert!(result.unwrap().is_err());
            } else {
                assert!(result.is_err());
            }
            assert_eq!(pool.available_bytes(), 0);
            drop(output);
            assert!(destroyed.load(Ordering::SeqCst));
            assert_eq!(pool.available_bytes(), total);
        }
    }

    #[tokio::test]
    async fn aborting_connection_destroys_socket_before_releasing_inflight_bytes() {
        let (mut output, frame, pool, destroyed, entered) = blocked(false).await;
        let total = frame.text.len();
        let task = tokio::spawn(async move { output.send_frame(frame).await });
        timeout(Duration::from_secs(1), entered.notified())
            .await
            .unwrap();
        assert_eq!(pool.available_bytes(), 0);
        task.abort();
        assert!(task.await.unwrap_err().is_cancelled());
        assert!(destroyed.load(Ordering::SeqCst));
        assert_eq!(pool.available_bytes(), total);
    }

    #[tokio::test]
    async fn partial_snapshot_writes_keep_the_entire_lease_until_socket_destruction() {
        let message = snapshot_message();
        let parts = encode_snapshot(&message, 512, tor_protocol::MAX_SNAPSHOT_BYTES * 2).unwrap();
        assert!(parts.len() > 2);
        let count = parts.len();
        let bytes: usize = parts.iter().map(String::len).sum();
        for fail in [false, true] {
            let pool = Arc::new(crate::outbound::Pool::new(crate::OutboundLimits {
                frame_bytes: 512,
                client_bytes: bytes,
                total_bytes: bytes,
            }));
            let (sender, mut receiver) = pool.channel(1).unwrap();
            sender.try_send_snapshot(&message).unwrap();
            let frame = receiver.try_recv_frame().unwrap();
            let destroyed = Arc::new(AtomicBool::new(false));
            let stream = Blocked {
                pool: pool.clone(),
                destroyed_while_charged: destroyed.clone(),
                entered: Arc::new(tokio::sync::Notify::new()),
                fail,
                writes_before_block: 1,
            };
            let socket = WebSocketStream::from_raw_socket(
                stream,
                Role::Server,
                Some(WebSocketConfig::default().write_buffer_size(0)),
            )
            .await;
            let mut output = Output::new(socket);
            let result = timeout(Duration::from_millis(10), output.send_frame(frame)).await;
            if fail {
                assert!(result.unwrap().is_err());
            } else {
                assert!(result.is_err());
            }
            let unwritten = output.in_flight[0].following.len();
            assert!(
                (1..count - 1).contains(&unwritten),
                "writing began and then blocked partway: {unwritten} of {count} parts unwritten"
            );
            assert_eq!(
                pool.available_bytes(),
                0,
                "all admitted parts remain charged"
            );
            drop(output);
            assert!(
                destroyed.load(Ordering::SeqCst),
                "destroy socket before releasing the lease"
            );
            assert_eq!(pool.available_bytes(), bytes);
        }
    }

    fn snapshot_message() -> ServerMessage {
        let samples = crate::fixture::current(tor_protocol::PROTOCOL_VERSION)
            .expect("regenerate current wire samples");
        assert_eq!(samples["protocol"], tor_protocol::PROTOCOL_VERSION);
        serde_json::from_value(
            samples["server"]
                .as_array()
                .unwrap()
                .iter()
                .find(|value| value["type"] == "snapshot")
                .unwrap()
                .clone(),
        )
        .unwrap()
    }

    struct DelayedWrites {
        delay: Pin<Box<tokio::time::Sleep>>,
    }

    impl AsyncRead for DelayedWrites {
        fn poll_read(
            self: Pin<&mut Self>,
            _: &mut Context<'_>,
            _: &mut ReadBuf<'_>,
        ) -> Poll<io::Result<()>> {
            Poll::Pending
        }
    }

    impl AsyncWrite for DelayedWrites {
        fn poll_write(
            mut self: Pin<&mut Self>,
            context: &mut Context<'_>,
            bytes: &[u8],
        ) -> Poll<io::Result<usize>> {
            if self.delay.as_mut().poll(context).is_pending() {
                return Poll::Pending;
            }
            self.delay
                .as_mut()
                .reset(tokio::time::Instant::now() + Duration::from_secs(2));
            Poll::Ready(Ok(bytes.len()))
        }
        fn poll_flush(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<io::Result<()>> {
            Poll::Ready(Ok(()))
        }
        fn poll_shutdown(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<io::Result<()>> {
            Poll::Ready(Ok(()))
        }
    }

    #[tokio::test(start_paused = true)]
    async fn final_queued_output_shares_one_drain_deadline() {
        let pool = crate::outbound::Pool::new(crate::OutboundLimits {
            frame_bytes: 512,
            client_bytes: 4096,
            total_bytes: 4096,
        });
        let (sender, mut receiver) = pool.channel(3).unwrap();
        let message = ServerMessage::Error {
            scope: ErrorScope::Transport {},
            request_id: None,
            code: ErrorCode::NotAttached,
            message: "Final explanation".into(),
        };
        for _ in 0..3 {
            sender.try_send_with(&message, encode_bounded_json).unwrap();
        }
        let socket = WebSocketStream::from_raw_socket(
            DelayedWrites {
                delay: Box::pin(tokio::time::sleep(Duration::from_secs(2))),
            },
            Role::Server,
            Some(WebSocketConfig::default().write_buffer_size(0)),
        )
        .await;
        let mut output = Output::new(socket);
        let started = Instant::now();
        assert!(output.drain(&mut receiver).await.is_err());
        assert_eq!(started.elapsed(), IO_TIMEOUT);
        assert!(
            !output.in_flight.is_empty(),
            "partial final output stays leased"
        );
        assert!(pool.available_bytes() < 4096);
        drop(output);
        assert_eq!(pool.available_bytes(), 4096);
    }

    #[tokio::test(start_paused = true)]
    async fn snapshot_parts_share_one_write_deadline() {
        let pool = crate::outbound::Pool::new(crate::OutboundLimits {
            frame_bytes: 512,
            client_bytes: 65536,
            total_bytes: 65536,
        });
        let (sender, mut receiver) = pool.channel(1).unwrap();
        sender.try_send_snapshot(&snapshot_message()).unwrap();
        let frame = receiver.try_recv_frame().unwrap();
        assert!(frame.following.len() >= 2);
        let charged = pool.available_bytes();
        let socket = WebSocketStream::from_raw_socket(
            DelayedWrites {
                delay: Box::pin(tokio::time::sleep(Duration::from_secs(2))),
            },
            Role::Server,
            Some(WebSocketConfig::default().write_buffer_size(0)),
        )
        .await;
        let mut output = Output::new(socket);
        let started = tokio::time::Instant::now();
        assert!(
            output.send_frame(frame).await.is_err(),
            "parts must not renew the transfer deadline"
        );
        assert_eq!(started.elapsed(), IO_TIMEOUT);
        assert_eq!(
            pool.available_bytes(),
            charged,
            "timed-out transfer remains leased until socket destruction"
        );
        drop(output);
        assert_eq!(pool.available_bytes(), 65536);
    }

    /// Counts the flushes that reach the TCP stream.
    struct CountedFlushes {
        stream: tokio::io::DuplexStream,
        flushes: Arc<std::sync::atomic::AtomicUsize>,
    }

    impl AsyncRead for CountedFlushes {
        fn poll_read(
            mut self: Pin<&mut Self>,
            context: &mut Context<'_>,
            buf: &mut ReadBuf<'_>,
        ) -> Poll<io::Result<()>> {
            Pin::new(&mut self.stream).poll_read(context, buf)
        }
    }

    impl AsyncWrite for CountedFlushes {
        fn poll_write(
            mut self: Pin<&mut Self>,
            context: &mut Context<'_>,
            bytes: &[u8],
        ) -> Poll<io::Result<usize>> {
            Pin::new(&mut self.stream).poll_write(context, bytes)
        }
        fn poll_flush(mut self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<io::Result<()>> {
            self.flushes.fetch_add(1, Ordering::SeqCst);
            Pin::new(&mut self.stream).poll_flush(context)
        }
        fn poll_shutdown(
            mut self: Pin<&mut Self>,
            context: &mut Context<'_>,
        ) -> Poll<io::Result<()>> {
            Pin::new(&mut self.stream).poll_shutdown(context)
        }
    }

    #[tokio::test]
    async fn queued_frames_share_one_flush_and_report_acknowledgements_in_order() {
        let pool = crate::outbound::Pool::new(crate::OutboundLimits::default());
        let (sender, mut receiver) = pool.channel(8).unwrap();
        let ServerMessage::Snapshot { snapshot, .. } = snapshot_message() else {
            unreachable!()
        };
        let ack = |id: &str| ServerMessage::Ack {
            context: snapshot.reply_context(),
            request_id: id.into(),
            receipt: RequestReceipt::Immediate {
                actor: snapshot.actor,
                branch: snapshot.branch.clone(),
                entry_id: None,
            },
        };
        for id in ["first", "second", "third"] {
            sender.try_send(ack(id)).unwrap();
        }
        let (stream, mut peer) = tokio::io::duplex(1 << 20);
        let flushes = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let socket = WebSocketStream::from_raw_socket(
            CountedFlushes {
                stream,
                flushes: flushes.clone(),
            },
            Role::Server,
            Some(WebSocketConfig::default().write_buffer_size(WRITE_BUFFER_BYTES)),
        )
        .await;
        let mut output = Output::new(socket);
        let first = receiver.try_recv_frame().unwrap();
        let acknowledged = output.send_batch(first, &mut receiver).await.unwrap();
        assert_eq!(acknowledged, ["first", "second", "third"]);
        assert_eq!(flushes.load(Ordering::SeqCst), 1, "one flush for the burst");
        assert!(output.in_flight.is_empty(), "flushed frames release leases");
        assert_eq!(
            pool.available_bytes(),
            crate::OutboundLimits::default().total_bytes
        );
        let mut client = WebSocketStream::from_raw_socket(&mut peer, Role::Client, None).await;
        for id in ["first", "second", "third"] {
            let Some(Ok(Message::Text(text))) = client.next().await else {
                panic!("ordered acknowledgement")
            };
            assert!(
                matches!(decode_response(&text).unwrap(), ServerMessage::Ack { request_id, .. } if request_id == id)
            );
        }
    }
}
