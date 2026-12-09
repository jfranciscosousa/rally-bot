# Rally (`rally-bot`): plan v1

A lean Rust Discord bot for one friend group. It creates events, tracks RSVPs, and opens a discussion thread for each event.

## Goals

- Low resource use and high reliability. Target: less than 20 MB RAM at idle, about a 15 MB image.
- State must survive restarts. Buttons and scheduled jobs must work after a redeploy.
- One bot instance serves multiple servers. Commands register globally for server installs. Each server has its own settings and events.

## Non-goals (v1)

- Recurring events
- Native Discord Scheduled Events
- Waitlists
- Portuguese date input
- Multi-guild support
- A creator role restriction
- New event pings (role mentions)

## Stack

| Concern | Choice |
|---|---|
| Discord | `poise` + `serenity`, intents: `GUILDS` only, minimal cache |
| Database | Postgres (Coolify), `sqlx` with compile-time checked queries and committed `.sqlx/` offline data |
| Time | `chrono` + `chrono-tz` |
| Date parsing | `interim` (natural-language English, for example `friday 8pm`) |
| Duration parsing | `humantime` (`2h`, `90m`) |
| Health | `axum` on an internal port |
| Logs | `tracing` with JSON output to stdout |
| TLS | `rustls` (no OpenSSL, so musl static builds work) |

## Commands

### `/settings` (admins only)

- `default_member_permissions = ADMINISTRATOR`, plus a runtime check.
- Options (all optional): `channel` (text channel), `timezone` (autocomplete over IANA names), `reminder` (choice).
- With no options, the command shows the current settings (ephemeral).

### `/events`

- Lists upcoming scheduled events (ephemeral), with title, `<t:...:R>` time, Going count, and a link to the message.

### `/event [timezone] [reminder]`

- `timezone`: autocomplete. Default: the guild setting.
- `reminder`: one of `15m | 30m | 1h | 2h | 1d | none`. Default: the guild setting.
- If no events channel is set, the bot replies with an ephemeral error: "An admin must run `/settings` first."
- Opens a modal with these fields:

| Field | Required | Example |
|---|---|---|
| Title | yes | Board game night |
| When | yes | `friday 8pm`, `2026-12-20 21:00` |
| Duration | no | `3h` |
| Location | no | Rui's place |
| Description | no | Bring snacks |

## Flows

### Create

1. Modal submit: parse **When** in the selected timezone. Reject a parse failure or a date in the past with an ephemeral error and a **Try again** button. The button reopens the modal with the previous input filled in. The input is held in memory for 15 minutes, keyed by user.
2. Insert the event row.
3. Post the embed and the buttons in the events channel.
4. Post a second message: `Thread about event <title>`. Create a public thread from this message. Use the event title as the thread name and set auto-archive to 7 days.
5. Post the RSVP and Manage buttons in the thread. Add the creator to the thread and RSVP the creator as Going.
6. If the event post fails, delete the event row and report the error. If thread setup fails, keep the event and retry setup from the scheduler. Reuse the starter message if it already exists.

### Embed

- Title, description, location, and time as `<t:unix:F>` + `<t:unix:R>`, duration, and creator.
- Fields: ✅ Going / ❓ Maybe / ❌ Not going, with up to 20 names each, then "+N more".
- Buttons: `✅ Going`, `❓ Maybe`, `❌ Not going`, `⚙️ Manage`.
- Footer state: Scheduled, Ended, or Cancelled.

### RSVP

- Button custom ID: `rsvp:{event_id}:{going|maybe|no}`.
- Save the RSVP. In the events channel, update the embed in the interaction response. In the thread, confirm the RSVP privately and update the embed in the events channel.
- Going or Maybe: add the user to the thread. Not going: do not remove the user from the thread.

### Manage

- `manage:{event_id}` checks that the user is the creator or has the `ADMINISTRATOR` permission (from `interaction.member.permissions`, so no cache is necessary).
- Authorized users get an ephemeral reply with **Edit** and **Cancel**. Other users get an ephemeral "Only the creator or an admin can manage this event."
- **Edit:** reopens the prefilled modal. If the time changes, post `🕐 Time changed: <t:...:F>` in the thread and reset `reminded_at`. Update the embed.
- **Cancel:** set the status to cancelled, update the embed, disable the buttons, post a notice in the thread, then archive and lock the thread.

### Component handling

All buttons go through the global `InteractionCreate` handler and are routed by the custom ID prefix. Do not use poise collectors for buttons, because collectors do not survive restarts.

## Scheduler

One Tokio task polls every 30 seconds. The jobs come from event columns, so no separate jobs table is necessary. Each job claims rows with `FOR UPDATE SKIP LOCKED` and sets its marker column in the same transaction, so a job runs only once.

| Job | Condition | Action |
|---|---|---|
| Reminder | `status = scheduled`, `reminder_minutes IS NOT NULL`, `reminded_at IS NULL`, `starts_at - reminder <= now()` | Post in the thread and ping Going and Maybe users. A message also unarchives the thread. |
| Ended | `status = scheduled`, `starts_at + duration <= now()` (duration defaults to 0) | Set status `ended`, update the embed, disable the RSVP buttons |
| Archive | `archived_at IS NULL`, `status <> cancelled`, `starts_at + 24h <= now()` | Archive the thread |
| Thread retry | `thread_id IS NULL`, `message_id IS NOT NULL` | Create the thread |

A reminder that is more than 1 hour late (for example, after downtime) is skipped and marked as sent. A stale ping is not useful.

## Data model

```sql
CREATE TYPE event_status AS ENUM ('scheduled', 'ended', 'cancelled');
CREATE TYPE rsvp_status  AS ENUM ('going', 'maybe', 'no');

CREATE TABLE guild_settings (
  guild_id                 BIGINT PRIMARY KEY,
  events_channel_id        BIGINT,
  default_tz               TEXT NOT NULL DEFAULT 'Europe/Lisbon',
  default_reminder_minutes INT  DEFAULT 60,           -- NULL = none
  updated_at               TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE TABLE events (
  id               BIGSERIAL PRIMARY KEY,
  guild_id         BIGINT NOT NULL,
  channel_id       BIGINT NOT NULL,
  message_id       BIGINT,
  thread_id        BIGINT,
  creator_id       BIGINT NOT NULL,
  title            TEXT NOT NULL,
  description      TEXT,
  location         TEXT,
  starts_at        TIMESTAMPTZ NOT NULL,
  duration_minutes INT,
  tz               TEXT NOT NULL,
  reminder_minutes INT,
  status           event_status NOT NULL DEFAULT 'scheduled',
  reminded_at      TIMESTAMPTZ,
  archived_at      TIMESTAMPTZ,
  created_at       TIMESTAMPTZ NOT NULL DEFAULT now(),
  updated_at       TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX events_due ON events (status, starts_at);

CREATE TABLE rsvps (
  event_id   BIGINT NOT NULL REFERENCES events(id) ON DELETE CASCADE,
  user_id    BIGINT NOT NULL,
  status     rsvp_status NOT NULL,
  updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  PRIMARY KEY (event_id, user_id)
);
```

Discord snowflakes fit in `BIGINT` as `i64`. The code converts them at the boundary.

## Module layout

```
src/
  main.rs          config, tracing, pool, migrations, start bot + health + scheduler
  config.rs        env vars
  commands/        settings.rs, event.rs, events.rs
  interactions/    mod.rs (custom ID router), rsvp.rs, manage.rs, retry.rs
  render.rs        embed + button builders (pure, unit-tested)
  timeparse.rs     when/duration parsing (pure, unit-tested)
  db/              settings.rs, events.rs, rsvps.rs
  scheduler.rs     poll loop + jobs
  health.rs        axum /health + `healthcheck` subcommand
migrations/
```

## Configuration (env)

| Var | Purpose |
|---|---|
| `DISCORD_TOKEN` | Bot token (Coolify secret) |
| `DATABASE_URL` | Postgres connection string |
| `HEALTH_PORT` | Default `8080` |
| `RUST_LOG` | Default `info` |

## Bot permissions

View Channel, Send Messages, Embed Links, Create Public Threads, Send Messages in Threads, Manage Threads (archive and lock). No privileged intents.

## Health

- `GET /health` returns 200 only if the gateway shard is connected and `SELECT 1` succeeds.
- The final image has no shell and no curl. The binary therefore has a `healthcheck` subcommand that calls the endpoint. Dockerfile: `HEALTHCHECK CMD ["/bot", "healthcheck"]`.
- To verify: how Coolify uses the Dockerfile `HEALTHCHECK` compared with its own curl-based check.

## Build and deploy

- Multi-stage Dockerfile: `cargo-chef` for dependency layer caching, target `x86_64-unknown-linux-musl`, final stage `scratch` (or `distroless/static`), and a non-root user.
- Release profile: `lto = "fat"`, `codegen-units = 1`, `strip = true`, `panic = "abort"`, `opt-level = 3`.
- Migrations run on startup (`sqlx::migrate!`).
- Coolify: Dockerfile build pack and a Postgres resource on the same network.

## CI (GitHub Actions)

- `cargo fmt --check`, `cargo clippy -D warnings`, `cargo test` with a Postgres service container (`#[sqlx::test]`).
- `cargo sqlx prepare --check`, which makes sure that `.sqlx/` is current.
- Docker build as a smoke test.

## Tests

- Unit: time parsing (timezones, DST, past dates), duration parsing, the permission check, and embed rendering (name truncation, states).
- DB: RSVP upsert, the scheduler claim queries (idempotency, the skip-late rule).
- Manual: on the production server. During development, point `/settings channel` to a private `#bot-test` channel. Stop the deployed bot while a local instance runs with the same token.

## Milestones

1. **M0 Scaffold:** Cargo project, config, tracing, DB pool, migrations, health, Dockerfile, CI.
2. **M1 Settings:** `/settings` with timezone autocomplete.
3. **M2 Create:** `/event`, modal, parsing, Try again, embed, thread.
4. **M3 RSVP:** buttons, embed update, thread add, `/events` list.
5. **M4 Manage:** edit and cancel.
6. **M5 Scheduler:** reminder, ended, archive, thread retry.
7. **M6 Deploy:** Coolify setup, production token, smoke test.

