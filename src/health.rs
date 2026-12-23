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
use serenity::all::ApplicationId;
use sqlx::PgPool;
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    net::{TcpListener, TcpStream},
    time::timeout,
};

use crate::{Error, homepage};

#[derive(Clone)]
pub struct HealthState {
    pub pool: PgPool,
    pub gateway_connected: Arc<AtomicBool>,
}

fn router(state: HealthState, application_id: ApplicationId) -> Router {
    Router::new()
        .route("/health", get(health))
        .with_state(state)
        .merge(homepage::router(application_id))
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

pub async fn serve(
    listener: TcpListener,
    pool: PgPool,
    gateway_connected: Arc<AtomicBool>,
    application_id: ApplicationId,
) -> io::Result<()> {
    axum::serve(
        listener,
        router(
            HealthState {
                pool,
                gateway_connected,
            },
            application_id,
        ),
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
        let (port, server) = start(router(
            HealthState {
                pool: pool.clone(),
                gateway_connected: gateway_connected.clone(),
            },
            ApplicationId::new(42),
        ))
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
    async fn homepage_serves_the_guild_invite_without_a_gateway_or_database() {
        let pool = PgPool::connect_lazy("postgres://localhost/rally").unwrap();
        pool.close().await;
        let (port, server) = start(router(
            HealthState {
                pool,
                gateway_connected: Arc::new(AtomicBool::new(false)),
            },
            ApplicationId::new(42),
        ))
        .await;
        let mut stream = TcpStream::connect((Ipv4Addr::LOCALHOST, port))
            .await
            .unwrap();
        stream
            .write_all(b"GET / HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n")
            .await
            .unwrap();
        let mut response = String::new();
        stream.read_to_string(&mut response).await.unwrap();
        let mut stream = TcpStream::connect((Ipv4Addr::LOCALHOST, port))
            .await
            .unwrap();
        stream
            .write_all(b"GET /favicon.svg HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n")
            .await
            .unwrap();
        let mut icon = String::new();
        stream.read_to_string(&mut icon).await.unwrap();
        server.abort();

        assert!(icon.starts_with("HTTP/1.1 200 OK\r\n"));
        assert!(icon.contains("content-type: image/svg+xml"));
        assert!(icon.contains("\r\n\r\n<svg"));
        let (headers, page) = response.split_once("\r\n\r\n").unwrap();
        assert!(page.contains("href=\"/favicon.svg\""));
        assert!(headers.starts_with("HTTP/1.1 200 OK\r\n"));
        assert!(headers.contains("content-type: text/html; charset=utf-8"));
        assert!(page.contains("Add Rally to Discord"));
        assert!(page.contains(concat!(
            "href=\"https://discord.com/oauth2/authorize?client_id=42&amp;integration_type=0",
            "&amp;scope=bot%20applications.commands&amp;permissions=326417566720\""
        )));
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
