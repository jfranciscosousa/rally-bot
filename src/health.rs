#![allow(dead_code, unused_variables)] // S4 removes these allowances when it implements health checks.

use std::{
    io,
    sync::{Arc, atomic::AtomicBool},
};

use axum::Router;
use sqlx::PgPool;
use tokio::net::TcpListener;

use crate::Error;

#[derive(Clone)]
pub struct HealthState {
    pub pool: PgPool,
    pub gateway_connected: Arc<AtomicBool>,
}

/// Build a router with GET /health. Return 200 only when the shard is connected
/// and SELECT 1 succeeds. Return 503 otherwise.
pub fn router(state: HealthState) -> Router {
    todo!()
}

/// Serve the health router on the bound internal listener.
pub async fn serve(
    listener: TcpListener,
    pool: PgPool,
    gateway_connected: Arc<AtomicBool>,
) -> io::Result<()> {
    todo!()
}

/// Request GET /health on loopback. Return an error on timeout, connection
/// failure, or any response other than 200.
pub async fn check(port: u16) -> Result<(), Error> {
    todo!()
}
