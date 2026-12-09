# Rally

A lean Rust Discord bot for events, RSVPs, and event threads.

## Add Rally to a server

1. In the Discord Developer Portal, enable **Guild Install** and select the `bot` and `applications.commands` scopes. Enable **Public Bot** if people other than the application owner should be able to invite Rally.
2. Start Rally with `DISCORD_TOKEN` and `DATABASE_URL`. One instance serves all installed servers. No server ID is required.
3. Share the Discord install link. A server admin can add Rally, then run `/settings` to pick that server's events channel.

See [the plan](docs/PLAN.md#bot-permissions) for bot permissions.
