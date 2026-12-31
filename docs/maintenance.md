# Maintenance

- CI builds and tests the image on pull requests and pushes to `master`. On `master`, the publish job loads the tested image after `checks` and `image` pass. It does not rebuild the image. The `deploy` job then pins the published digest in Coolify and starts the rollout. Rally applies migrations at startup.
- `scripts/deploy-coolify.sh` uses the Coolify 4.7.13 API. Read the API changes before you upgrade Coolify. The token is the `COOLIFY_API_TOKEN` secret in the GitHub `production` environment. It needs `read`, `write`, and `deploy`.
- The deploy job connects with Tailscale. It needs the `TS_OAUTH_CLIENT_ID` and `TS_AUDIENCE` secrets in the `production` environment.
- If the `deploy` job fails, read the deployment in Coolify before you run the job again. A failed rollout can leave the new digest pinned. To roll back, revert the commit on `master`.
- CI, the image smoke test, and local development use PostgreSQL 18.7. The documented production major is 18. Do not take PostgreSQL 19 until a planned production upgrade. Checked 2026-12-31.
- Keep the container `--pids-limit` at `1024` or higher. Blood needs task-pool carrier threads for `with_timeout`; a low limit makes health and timed Discord operations fail. `/health` reports `tasks:false` and logs the width and carrier limit when this happens.
- The Dockerfile pins `debian:bookworm-slim` by digest for the builder and the runtime. Update both together. Blood is pinned by version and SHA-256 in the Dockerfile, CI, `mise.toml`, and `package.blood`.
- Blood is pre-alpha. Rally uses the pinned AWS-LC backend for Discord TLS and PostgreSQL authentication. Blood still warns that its TLS and cryptography bindings are unaudited. Keep the native archives pinned through the Blood release and verify the Discord connection and database login after each upgrade. Use a system Clang on Linux: Blood rejects native dependency headers outside the package and system include paths. Checked 2026-12-31.
- [blood-web](https://github.com/anomalyco/blood-web) renders the homepage. It has no release tags, so `package.blood` pins a commit. The pinned commit passed upstream CI with Blood 0.0.28. Check the homepage after each update of this dependency or Blood.
- Keep Debian bookworm for the runtime. Later releases move old timezone names, such as `US/Eastern`, to `tzdata-legacy`. Move to a newer release only after the image includes and tests the legacy aliases. The bookworm-slim digest was current on 2026-12-31.

## Dependency audit

Checked 2026-12-31. GitHub Dependabot alerts are disabled for this repository. Blood has no package advisory scanner in this project. The upstream Blood advisories list three affected entries for 0.0.25, all fixed in 0.0.27. Blood 0.0.28 includes the fixes.

- [GHSA-cjp6-mwgm-9966](https://github.com/anomalyco/blood/security/advisories/GHSA-cjp6-mwgm-9966): direct build tool; affected dependency capability checks during a build.
- [GHSA-xh9g-vrx9-f333](https://github.com/anomalyco/blood/security/advisories/GHSA-xh9g-vrx9-f333) and [GHSA-vxf9-xjvc-7xfx](https://github.com/anomalyco/blood/security/advisories/GHSA-vxf9-xjvc-7xfx): Blood packages, not reachable in Rally. The lockfile has neither `proto` nor `bsqlite`.

The upstream advisory lists for discord.blood and blood-web were empty. No published AWS-LC advisory matched the 5.19.0 version bundled with Blood 0.0.28. This is not a full scan of the compiler, its packages, or the container.

## Upgrade Blood and discord.blood

1. Read the Blood release notes and `UPGRADE.md`. Check that the discord.blood release supports the new Blood version.
2. Change the Blood version in `package.blood`, `mise.toml`, `Dockerfile`, `.github/workflows/ci.yml`, `README.md`, and `AGENTS.md`. Change the archive checksum in `Dockerfile` and `ci.yml`.
3. Change both discord.blood tags in `package.blood` and the version in `AGENTS.md`.
4. Run `blood rewrite --to VERSION --from OLD_VERSION`, then `blood pkg update`, then `mise run check`.

## Remove the SQLx switch

An earlier version of Rally used SQLx for its migrations. The first Blood start records them for `sql.migrate`. The production health check passed on 2026-12-31, but it does not show whether any retained database backup still needs the SQLx bridge. Keep the bridge until the oldest supported backup has a populated `schema_migrations` table. Then delete:

- `src/db/baseline.blood`, its call in `src/db/migrate.blood`, and the `BaselineError` arm in `src/main.blood`.
- The SQLx tests in `src/db/migrate_tests.blood`.
- `scripts/fixtures/sqlx-migrated.sql` and the steps that use it in `scripts/smoke-image.sh`.
- This section, and the fixture notes below.

Keep the URL parameter filter in `src/db/pool.blood`. Blood 0.0.28 still rejects legacy SQLx URL parameters. Remove the filter when the parser accepts these parameters or when the production URL no longer uses them. Do not print the URL to check this.

## Startup smoke test

CI runs `scripts/smoke-image.sh IMAGE` on an isolated Docker network. To run the database and startup checks without Docker, pass `--binary /absolute/path/to/bot`. Set `PGPORT` to a disposable local PostgreSQL 18 instance with TLS off and password authentication for `postgres`. Set its test password to `rally-smoke-db-password`. The script creates and drops its own databases. `HEALTH_PORT` selects a free local port and defaults to `18080`. For example:

```sh
mise exec -- env PGPORT=29876 scripts/smoke-image.sh --binary /absolute/path/to/bot
```

The fixture at `scripts/fixtures/sqlx-migrated.sql` is a database that revision `170516f6157ee02e90b58cdd6c3babee9aafe014` migrated, with synthetic settings, events, and RSVPs. Do not edit its SQLx rows.
