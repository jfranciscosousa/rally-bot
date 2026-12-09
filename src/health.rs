use std::{
    collections::BTreeMap,
    io,
    net::Ipv4Addr,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

use anyhow::{Context, ensure};
use axum::{Json, Router, extract::State, http::StatusCode, routing::get};
use sqlx::PgPool;
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    net::{TcpListener, TcpStream},
    time::timeout,
};

use crate::Error;

#[derive(Clone)]
pub struct HealthState {
    pub pool: PgPool,
    pub gateway_connected: Arc<AtomicBool>,
}

/// Build a router with GET /health. Return 200 only when the shard is connected
/// and SELECT 1 succeeds. Return 503 otherwise.
pub fn router(state: HealthState) -> Router {
    Router::new()
        .route("/health", get(health))
        .with_state(state)
}

async fn health(
    State(state): State<HealthState>,
) -> (StatusCode, Json<BTreeMap<&'static str, bool>>) {
    let db = matches!(
        timeout(
            Duration::from_secs(2),
            sqlx::raw_sql("SELECT 1").execute(&state.pool),
        )
        .await,
        Ok(Ok(_))
    );
    let gateway = state.gateway_connected.load(Ordering::Relaxed);
    let status = if gateway && db {
        StatusCode::OK
    } else {
        StatusCode::SERVICE_UNAVAILABLE
    };
    (
        status,
        Json(BTreeMap::from([("gateway", gateway), ("db", db)])),
    )
}

/// Serve the health router on the bound internal listener.
pub async fn serve(
    listener: TcpListener,
    pool: PgPool,
    gateway_connected: Arc<AtomicBool>,
) -> io::Result<()> {
    axum::serve(
        listener,
        router(HealthState {
            pool,
            gateway_connected,
        }),
    )
    .await
}

/// Request GET /health on loopback. Return an error on timeout, connection
/// failure, or any response other than 200.
pub async fn check(port: u16) -> Result<(), Error> {
    timeout(Duration::from_secs(3), async {
        let mut stream = TcpStream::connect((Ipv4Addr::LOCALHOST, port))
            .await
            .context("connect to health endpoint")?;
        let request =
            format!("GET /health HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n");
        stream.write_all(request.as_bytes()).await?;

        let mut line = Vec::new();
        BufReader::new(stream.take(8192))
            .read_until(b'\n', &mut line)
            .await?;
        let line = line
            .strip_suffix(b"\r\n")
            .context("invalid HTTP status line")?;
        let mut parts = line.splitn(3, |&byte| byte == b' ');
        ensure!(
            matches!(parts.next(), Some(b"HTTP/1.0" | b"HTTP/1.1")),
            "invalid HTTP version"
        );
        let status = parts.next().context("missing HTTP status")?;
        ensure!(
            status == b"200",
            "health endpoint returned status {}",
            String::from_utf8_lossy(status)
        );
        Ok(())
    })
    .await
    .context("health check timed out")?
}

#[cfg(test)]
mod tests {
    use super::*;

    async fn start(app: Router) -> (u16, tokio::task::JoinHandle<io::Result<()>>) {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let server = tokio::spawn(async move { axum::serve(listener, app).await });
        (port, server)
    }

    #[sqlx::test]
    async fn router_checks_gateway_and_database(pool: PgPool) {
        let gateway_connected = Arc::new(AtomicBool::new(true));
        let (port, server) = start(router(HealthState {
            pool: pool.clone(),
            gateway_connected: gateway_connected.clone(),
        }))
        .await;

        check(port).await.unwrap();
        gateway_connected.store(false, Ordering::Relaxed);
        assert_eq!(
            check(port).await.unwrap_err().to_string(),
            "health endpoint returned status 503"
        );
        gateway_connected.store(true, Ordering::Relaxed);
        pool.close().await;
        assert_eq!(
            check(port).await.unwrap_err().to_string(),
            "health endpoint returned status 503"
        );
        server.abort();
    }

    #[tokio::test]
    async fn check_accepts_only_status_200() {
        let (port, server) =
            start(Router::new().route("/health", get(|| async { StatusCode::OK }))).await;
        check(port).await.unwrap();
        server.abort();

        let (port, server) = start(
            Router::new().route("/health", get(|| async { StatusCode::SERVICE_UNAVAILABLE })),
        )
        .await;
        assert!(check(port).await.is_err());
        server.abort();
    }

    #[tokio::test]
    async fn check_rejects_closed_port() {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
        let port = listener.local_addr().unwrap().port();
        drop(listener);
        assert_eq!(
            check(port).await.unwrap_err().to_string(),
            "connect to health endpoint"
        );
    }
}
