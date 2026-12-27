# Maintenance

- Serenity 0.12.5 uses native TLS for Discord because its rustls WebSocket dependencies have security advisories. Revisit when Serenity supports a patched rustls WebSocket stack. Checked 2026-12-18.
- `chrono` 0.4.46, `chrono-tz` 0.10.4, and `humantime` 2.4.0 have RustSec unmaintained warnings. Revisit when maintained replacements support Rally's date and duration parsing and SQLx integration. Checked 2026-12-18.
- CI builds a smoke-test image for branches. Only a successful push to `master` publishes the GHCR image. Coolify then reads and deploys that image automatically, so a merge to `master` is a production deploy. Rally applies migrations at startup.
- CI and local development use PostgreSQL 18, the production version.
- The Dockerfile pins `debian:bookworm-slim` by digest for the builder and the runtime. Update both together. Blood is pinned by version and SHA-256 in the Dockerfile, CI, `mise.toml`, and `package.blood`.
- Blood's TLS and cryptography are unaudited. Rally uses them for Discord and can use them for PostgreSQL.
