mod auth;
mod snapshot;

use axum::{
    Router,
    extract::{DefaultBodyLimit, Request, State},
    http::{HeaderValue, StatusCode, header},
    middleware::{self, Next},
    response::Response,
    routing::{get, post},
};
use rusqlite::Connection;
use std::{
    env,
    io::{self, Read, Write},
    net::{SocketAddr, TcpStream},
    path::PathBuf,
    sync::{Arc, Mutex},
    time::Duration,
};
use tokio::{net::TcpListener, sync::Semaphore, task};

type ApiResult<T> = Result<T, StatusCode>;
type App = Arc<Service>;
const INTERNAL: StatusCode = StatusCode::INTERNAL_SERVER_ERROR;

struct Service {
    db: Mutex<Connection>,
    registration: bool,
    attempts: Mutex<auth::Attempts>,
    hashing: Arc<Semaphore>,
    uploads: Semaphore,
}

impl Service {
    // All disk access runs off the async runtime. A single connection serializes
    // each token check with its corresponding read or compare-and-swap.
    async fn query<T: Send + 'static>(
        self: &Arc<Self>,
        operation: impl FnOnce(&mut Connection) -> ApiResult<T> + Send + 'static,
    ) -> ApiResult<T> {
        let app = self.clone();
        task::spawn_blocking(move || {
            let mut db = app.db.lock().map_err(|_| INTERNAL)?;
            operation(&mut db)
        })
        .await
        .map_err(|_| INTERNAL)?
    }
}

async fn health(State(app): State<App>) -> ApiResult<&'static str> {
    app.query(|db| {
        db.query_row("SELECT count(*) FROM sqlite_schema", [], |_| Ok("ok"))
            .map_err(|_| StatusCode::SERVICE_UNAVAILABLE)
    })
    .await
}

async fn no_store(request: Request, next: Next) -> Response {
    let mut response = next.run(request).await;
    response.headers_mut().insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static("private, no-store"),
    );
    response
}

fn router(db: Connection, registration: bool) -> rusqlite::Result<Router> {
    db.execute_batch(
        "PRAGMA foreign_keys = ON;
         PRAGMA synchronous = FULL;
         CREATE TABLE IF NOT EXISTS accounts(
             id INTEGER PRIMARY KEY,
             username TEXT NOT NULL UNIQUE,
             password_hash TEXT NOT NULL,
             revision INTEGER NOT NULL DEFAULT 0,
             snapshot BLOB
         ) STRICT;
         CREATE TABLE IF NOT EXISTS sessions(
             digest BLOB PRIMARY KEY,
             account INTEGER NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
             expires INTEGER NOT NULL
         ) STRICT;
         CREATE INDEX IF NOT EXISTS expiry ON sessions(expires);",
    )?;
    let app = Arc::new(Service {
        db: Mutex::new(db),
        registration,
        attempts: Mutex::default(),
        hashing: Arc::new(Semaphore::new(2)),
        uploads: Semaphore::new(2),
    });
    Ok(Router::new()
        .route("/healthz", get(health))
        .route("/v1/register", post(auth::register))
        .route("/v1/login", post(auth::login))
        .route("/v1/logout", post(auth::logout))
        .layer(DefaultBodyLimit::max(4096))
        .route(
            "/v1/snapshot",
            get(snapshot::read)
                .head(snapshot::head)
                .put(snapshot::write),
        )
        .layer(middleware::from_fn(no_store))
        .with_state(app))
}

// Keep the runtime image free of shell scripts and HTTP client packages.
fn healthcheck(bind: SocketAddr) -> io::Result<()> {
    let addr = if bind.ip().is_unspecified() {
        SocketAddr::from(([127, 0, 0, 1], bind.port()))
    } else {
        bind
    };
    let timeout = Duration::from_secs(3);
    let mut socket = TcpStream::connect_timeout(&addr, timeout)?;
    socket.set_read_timeout(Some(timeout))?;
    socket.set_write_timeout(Some(timeout))?;
    socket.write_all(b"GET /healthz HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n")?;
    let mut status = [0; 12];
    socket.read_exact(&mut status)?;
    if &status == b"HTTP/1.1 200" {
        Ok(())
    } else {
        Err(io::Error::other("sync server unavailable"))
    }
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let bind = env::var("SALLOS_BIND")
        .unwrap_or_else(|_| "127.0.0.1:8787".into())
        .parse()?;
    if env::args().nth(1).as_deref() == Some("--healthcheck") {
        return Ok(healthcheck(bind)?);
    }
    let path = env::var_os("SALLOS_DB_PATH")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("sync.sqlite3"));
    let registration = env::var("SALLOS_ALLOW_REGISTRATION")
        .unwrap_or_else(|_| "false".into())
        .parse()?;
    let routes = router(Connection::open(path)?, registration)?;
    let listener = TcpListener::bind(bind).await?;
    eprintln!("SallosIME sync listening on {bind}, registration={registration}");
    axum::serve(listener, routes).await?;
    Ok(())
}

#[cfg(test)]
mod tests;
