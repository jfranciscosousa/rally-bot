# Rally

A lean Rust Discord bot for events, RSVPs, and event threads.

## Add Rally to a server

1. In the Discord Developer Portal, enable **Guild Install** and select the `bot` and `applications.commands` scopes. Enable **Public Bot** if people other than the application owner should be able to invite Rally.
2. Start Rally with `DISCORD_TOKEN` and `DATABASE_URL`. One instance serves all installed servers. No server ID is required.
3. Open the Rally homepage at `/` on `HEALTH_PORT` (8080 by default). Click **Add Rally to Discord**, select a server you manage, and run `/settings` to choose that server's events channel.

To share the homepage, route a public HTTPS domain to the same port. The homepage builds the invite link from Rally's Discord application ID. No extra environment variable is required. Keep health checks pointed at `/health`.

See [the plan](docs/PLAN.md#bot-permissions) for bot permissions.
