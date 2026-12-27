# Maintenance

- Serenity 0.12.5 uses native TLS for Discord because its rustls WebSocket dependencies have security advisories. Revisit when Serenity supports a patched rustls WebSocket stack. Checked 2026-12-18.
- `chrono` 0.4.46, `chrono-tz` 0.10.4, and `humantime` 2.4.0 have RustSec unmaintained warnings. Revisit when maintained replacements support Rally's date and duration parsing and SQLx integration. Checked 2026-12-18.
- CI builds and tests the image on pull requests and pushes to `master`. On `master`, the publish job loads the tested image after `checks` and `image` pass. It does not rebuild the image. Coolify deploys it automatically. Rally applies migrations at startup.
- CI and local development use PostgreSQL 18, the production version.
- The Dockerfile pins `debian:bookworm-slim` by digest for the builder and the runtime. Update both together. Blood is pinned by version and SHA-256 in the Dockerfile, CI, `mise.toml`, and `package.blood`.
- Blood's TLS and cryptography are unaudited. Rally uses them for Discord and can use them for PostgreSQL.

## Startup smoke test

CI runs `scripts/smoke-image.sh IMAGE` on an isolated Docker network. To run the database and startup checks without Docker, pass `--binary /absolute/path/to/bot`. Set `PGPORT` to a disposable local PostgreSQL 18 instance with TLS off and password authentication for `postgres`. Set its test password to `rally-smoke-db-password`. The script creates and drops its own databases. `HEALTH_PORT` selects a free local port and defaults to `18080`. For example:

```sh
mise exec -- env PGPORT=29876 scripts/smoke-image.sh --binary /absolute/path/to/bot
```

The fixture at `scripts/fixtures/sqlx-migrated.sql` comes from Rust commit `170516f6157ee02e90b58cdd6c3babee9aafe014`. Build that revision with `SQLX_OFFLINE=true cargo build --locked --release`. Start the binary with an empty PostgreSQL 18 database and `DISCORD_TOKEN=rally-smoke-not-a-token`. It runs the real SQLx migrations before Discord refuses the token. Add synthetic settings for two guilds, events in all three states, and RSVPs in all three states. Include nullable fields, Discord message IDs, and a timestamp with microseconds. Export the database with PostgreSQL 18:

```sh
pg_dump --no-owner --no-privileges --restrict-key=RallySQLxFixture -d rally_fixture > scripts/fixtures/sqlx-migrated.sql
```

Keep the SQLx rows as generated. They include the original descriptions, timestamps, checksums, and execution times.
