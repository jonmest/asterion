//! A bad network between the client and a real server.

use std::net::SocketAddr;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use asterion_runtime_io::reactor;
use tokio::io::{self, AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::task::AbortHandle;
use tokio::time;

/// What passes through.
const EVERYTHING: u64 = u64::MAX;

/// Passes bytes on, until it is told not to.
pub(super) struct Proxy {
    pub(super) address: SocketAddr,
    /// How many bytes of the server each new connection still passes on.
    left: Arc<AtomicU64>,
    /// 0 passes the answers of the server on, 1 keeps them.
    mute: Arc<AtomicU64>,
    /// How many bytes of the server were passed on.
    passed: Arc<AtomicU64>,
    connections: Arc<Mutex<Vec<AbortHandle>>>,
}

impl Proxy {
    pub(super) fn new(server: String) -> Proxy {
        reactor::tokio().block_on(async {
            let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let proxy = Proxy {
                address: listener.local_addr().unwrap(),
                left: Arc::new(AtomicU64::new(EVERYTHING)),
                mute: Arc::default(),
                passed: Arc::default(),
                connections: Arc::default(),
            };
            let left = Arc::clone(&proxy.left);
            let mute = Arc::clone(&proxy.mute);
            let passed = Arc::clone(&proxy.passed);
            let connections = Arc::clone(&proxy.connections);
            drop(reactor::tokio().spawn(async move {
                while let Ok((client, _)) = listener.accept().await {
                    let passing = pass(
                        client,
                        server.clone(),
                        left.load(Ordering::SeqCst),
                        Arc::clone(&mute),
                        Arc::clone(&passed),
                    );
                    let passing = tokio::spawn(passing);
                    connections.lock().unwrap().push(passing.abort_handle());
                }
            }));
            proxy
        })
    }

    /// How many bytes of the server were passed on.
    pub(super) fn passed(&self) -> u64 {
        self.passed.load(Ordering::SeqCst)
    }

    /// Closes all connections.
    pub(super) fn cut(&self) {
        for connection in self.connections.lock().unwrap().drain(..) {
            connection.abort();
        }
    }

    /// New connections end after this many bytes of the server.
    pub(super) fn cut_after(&self, bytes: Option<u64>) {
        self.left
            .store(bytes.unwrap_or(EVERYTHING), Ordering::SeqCst);
    }

    /// The answers of the server do not arrive any more, but it hears everything.
    pub(super) fn mute(&self) {
        self.mute.store(1, Ordering::SeqCst);
    }

    /// The answers arrive again, also those from before.
    pub(super) fn unmute(&self) {
        self.mute.store(0, Ordering::SeqCst);
    }
}

async fn pass(
    client: TcpStream,
    server: String,
    mut left: u64,
    mute: Arc<AtomicU64>,
    passed: Arc<AtomicU64>,
) {
    let server = TcpStream::connect(server).await.unwrap();
    client.set_nodelay(true).unwrap();
    server.set_nodelay(true).unwrap();
    let (mut from_client, mut to_client) = client.into_split();
    let (mut from_server, mut to_server) = server.into_split();
    let there = tokio::spawn(async move { io::copy(&mut from_client, &mut to_server).await });
    let mut piece = vec![0; 16 * 1024];
    while left > 0 {
        let Ok(count @ 1..) = from_server.read(&mut piece).await else {
            break;
        };
        while mute.load(Ordering::SeqCst) == 1 {
            time::sleep(Duration::from_millis(5)).await;
        }
        let count = count.min(usize::try_from(left).unwrap_or(usize::MAX));
        left -= u64::try_from(count).unwrap();
        passed.fetch_add(u64::try_from(count).unwrap(), Ordering::SeqCst);
        if to_client.write_all(&piece[..count]).await.is_err() {
            break;
        }
    }
    there.abort();
}
