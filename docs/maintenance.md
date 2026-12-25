# Maintenance

- Serenity 0.12.5 uses native TLS for Discord because its rustls WebSocket dependencies have security advisories. Revisit when Serenity supports a patched rustls WebSocket stack. Checked 2026-12-18.
- `chrono` 0.4.46, `chrono-tz` 0.10.4, and `humantime` 2.4.0 have RustSec unmaintained warnings. Revisit when maintained replacements support Rally's date and duration parsing and SQLx integration. Checked 2026-12-18.
- CI builds a smoke-test image for branches. Only a successful push to `master` publishes the GHCR image. Rally applies migrations at startup; publishing an image does not establish whether a host deploys it automatically.
- CI uses PostgreSQL 19. The production database version and upgrade process are not established by this repository.
- The Dockerfile pins the Rust builder image by digest. Update the digest together with the Rust version tag. The runtime image is not pinned, so each uncached build gets current Debian packages. Checked 2026-12-25.
