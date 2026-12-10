# Rally

A lean Rust Discord bot for events, RSVPs, and event threads.

## Add Rally to a server

1. In the Discord Developer Portal, enable **Guild Install** and select the `bot` and `applications.commands` scopes. Enable **Public Bot** if people other than the application owner should be able to invite Rally.
2. Start Rally with `DISCORD_TOKEN` and `DATABASE_URL`. One instance serves all installed servers. No server ID is required.
3. Open the Rally homepage at `/` on `HEALTH_PORT` (8080 by default). Click **Add Rally to Discord**, select a server you manage, and run `/settings` to choose that server's events channel.

To share the homepage, route a public HTTPS domain to the same port. The homepage builds the invite link from Rally's Discord application ID. No extra environment variable is required. Keep health checks pointed at `/health`.

See [the plan](docs/PLAN.md#bot-permissions) for bot permissions.

## Add an event to your calendar

Select **Add to calendar** on the event post. For an older post without the button, right-click it on desktop or press and hold it on mobile, then select **Apps → Add to calendar**.

Rally sends a private reply with an `.ics` file and a Google Calendar shortcut when the details fit in a link. Open or import the file in your calendar app. If Discord only downloads it, open it from your device's files or use your calendar app's import option.

If the event has no duration, the export uses one hour. The export does not sync later edits or cancellations.

If Discord blocks the attachment in an existing server, grant Rally **Attach Files** in the events channel.
