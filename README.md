# Rally

Rally is a Discord bot that helps a group plan events. Members create events, RSVP with buttons, and talk in a thread for each event. One instance serves many servers.

## Features

- `/event` opens a form for a new event. Rally posts an embed with **Going**, **Maybe**, and **Not going** buttons in the events channel and opens a thread for the event.
- Rally posts a copy of the event card with the same buttons inside the thread. Members can RSVP from either copy.
- Members who choose **Going** or **Maybe** join the event thread.
- The creator or a server admin can edit or cancel an event with the **Manage** button. A cancelled event loses its buttons and details, its thread is renamed and locked, and the Going and Maybe users get a mention.
- Rally sends a reminder in the thread before the event starts. It pings members who chose **Going** or **Maybe**.
- Rally marks events as ended when they finish and archives their threads 24 hours after the start.
- **Add to calendar** sends a private `.ics` file for an event. See [Add an event to your calendar](#add-an-event-to-your-calendar).
- `/events` lists upcoming events.
- `/settings` (admins only) sets the events channel, the default timezone, and the default reminder for the server.

The **When** field accepts English dates such as `friday 8pm`, `31st december 7pm`, or `2026-12-20 21:00`. The **Duration** field accepts values such as `3h` or `90m`.

## Run Rally

### Requirements

- A Discord application with a bot user.
- PostgreSQL.
- Docker to run the image, or [Blood](https://github.com/anomalyco/blood) 0.0.28 and Clang 16 or later to build from source.

### Configure the Discord application

1. In the [Discord Developer Portal](https://discord.com/developers/applications), open your application.
2. Under **Installation**, enable **Guild Install** with the `bot` and `applications.commands` scopes.
3. Give the bot these permissions: View Channel, Send Messages, Embed Links, Attach Files, Create Public Threads, Send Messages in Threads, and Manage Threads.
4. Enable **Public Bot** if people other than the application owner must be able to add Rally.
5. Copy the bot token. Rally does not need privileged intents.

### Environment variables

| Variable | Required | Default | Purpose |
|---|---|---|---|
| `DISCORD_TOKEN` | Yes | | Discord bot token. Keep it secret. |
| `DATABASE_URL` | Yes | | PostgreSQL connection string. |
| `HEALTH_PORT` | No | `8080` | Port for the homepage and `/health`. |
| `LOG_LEVEL` | No | `info` | Minimum level for JSON logs on stdout: `trace`, `debug`, `info`, `warn`, or `error`. |

See [`.env.example`](.env.example).

### Start

With Docker:

```sh
docker build --tag rally-bot .
docker run --env-file .env --publish 8080:8080 rally-bot
```

From source:

```sh
set -a; . ./.env; set +a
blood pkg fetch
blood run --release
```

Rally does not read `.env` files itself. Export the variables before you start it.

For local development, use mise instead. It installs the tools, runs a local PostgreSQL, and loads `.env` for you. See [Set up](AGENTS.md#set-up).

Rally applies database migrations on startup. Run one instance for each Discord token. Two instances with the same token handle the same interactions.

### Add Rally to a server

1. Open the homepage at `http://<host>:<HEALTH_PORT>/`.
2. Click **Add Rally to Discord** and select a server that you manage.
3. In that server, run `/settings channel:#events` to choose the events channel. Members cannot create events until an admin sets the channel. Rally reports any permissions that it does not have in that channel.

To share the homepage, route a public HTTPS domain to `HEALTH_PORT`. Rally builds the invite link from its Discord application ID.

### Health checks

`GET /health` returns `200` only when the Discord gateway is connected, the task pool can run concurrent work, and the database responds. The JSON body has `db`, `gateway`, and `tasks` booleans. The Docker image uses `/bot healthcheck` as its `HEALTHCHECK`.

## Add an event to your calendar

Select **Add to calendar** on the event post. For an older post without the button, right-click it on desktop or press and hold it on mobile, then select **Apps → Add to calendar**.

Rally sends a private reply with an `.ics` file. It also adds a Google Calendar link when the details fit in a link. Open or import the file in your calendar app. If Discord only downloads the file, open it from your device's files or use the import option of your calendar app.

If the event has no duration, the export uses one hour. The export does not sync later edits or cancellations.

If Discord blocks the attachment in an existing server, give Rally the **Attach Files** permission in the events channel.

## Contribute

See [AGENTS.md](AGENTS.md) for the code layout, conventions, and required checks. These instructions apply to people and coding agents.

Open a pull request against `master`. Only the repository owner can push directly to `master`. The `checks` CI job must pass before the pull request can merge. Pull requests merge with squash merge only.
