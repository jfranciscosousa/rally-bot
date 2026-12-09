# S04: Health and Docker

## Goal
Implement `src/health.rs` and add a musl `scratch` Dockerfile.

## Spec
- `GET /health` returns 200 only if `gateway_connected` is true and `SELECT 1` succeeds on the pool (timeout 2 s). Otherwise 503. Body: small JSON, for example `{"gateway":true,"db":true}`.
- `serve` uses `axum::serve` with the bound listener.
- `check(port)` is the `healthcheck` subcommand: request `GET /health` on `127.0.0.1:port` with a 3 s total timeout. Use a raw HTTP/1.1 request over `tokio::net::TcpStream` (no new HTTP client crate). Return Ok only for status 200.
- The final image has no shell and no curl. Dockerfile:
  - Multi-stage with `cargo-chef` for dependency caching.
  - Target `x86_64-unknown-linux-musl`, `SQLX_OFFLINE=true`.
  - Final stage `scratch`, binary at `/bot`, CA certificates are not needed if rustls uses webpki roots (check the serenity and sqlx TLS features; report what you find), non-root user (`USER 10001:10001`).
  - `HEALTHCHECK CMD ["/bot", "healthcheck"]`, `EXPOSE 8080`, `ENTRYPOINT ["/bot"]`.
- `.dockerignore`: exclude `target/`, `.git/`, `.env`.

## You own
- `src/health.rs`, `Dockerfile`, `.dockerignore`. Remove the `#![allow(...)]` line in `health.rs`.

## Contracts you use (do not change)
```rust
pub struct HealthState { pub pool: PgPool, pub gateway_connected: Arc<AtomicBool> }
pub fn router(state: HealthState) -> Router;
pub async fn serve(listener: TcpListener, pool: PgPool, gateway_connected: Arc<AtomicBool>) -> io::Result<()>;
pub async fn check(port: u16) -> Result<(), Error>; // Error = anyhow::Error
```
`main.rs` already calls `serve` and `check`.

## Out of scope
- Coolify setup (S10).

## Acceptance
- Tests: router returns 200 when connected and DB is up; 503 when the flag is false (use `#[sqlx::test]` for the pool and `tower::ServiceExt::oneshot` or a real listener); `check` returns Ok against a local server returning 200 and Err for 503 and for a closed port. Add `tower` or `http-body-util` as dev-dependencies only if necessary, and report it.
- Docker is not installed, so you cannot build the image. Instead, try `rustup target add x86_64-unknown-linux-musl` and `cargo build --release --target x86_64-unknown-linux-musl`. Report the binary size (target: image < 25 MB). If the musl build fails for a reason outside your files, report it.
- All gates from `AGENTS.md` pass.

## Environment
- Local Postgres (trust auth): `export DATABASE_URL=postgres://postgres@127.0.0.1:5433/rally`. Run `cargo sqlx migrate run` once. If it is down, use the start command in `AGENTS.md`.
- Docker is not installed. There is no Git remote. Commit on your branch. Do not push or merge.
- Read `AGENTS.md` first. Do not read `docs/PLAN.md` or files outside your slice except to look up a contract.

## Report (10 lines maximum)
Branch <name>, head <SHA>, gates <pass/fail>.
Deviations: <none or list>.
Contract change requests: <none or list>.
