# Slice status

Local repo, no remote. Workers commit on `fs/rally-sNN-<name>` branches. The orchestrator merges into `main`.
Model split: 50% `claude-sonnet-5-5`, 50% `gpt-6.2-sol`, rebalanced by 5-hour usage (`~/.cache/rally-orch/usage.py`). Reviews use the other model.

| Slice | Model | Reviewer | State | Branch | Notes |
|---|---|---|---|---|---|
| S0 Skeleton | sol | sonnet | merged | fs/rally-s00-skeleton | Orchestrator added `ReminderChoice::minutes` and `DiscordActions::add_thread_member`. |
| S1 Time parsing | sonnet | sol | merged | fs/rally-s01-timeparse | Rejects explicit zones; lowercases input (interim panics on uppercase AM/PM). "in N hours" uses wall-clock time across DST. |
| S2 Render | sol | sonnet | merged | fs/rally-s02-render | |
| S3 DB layer | sonnet | sol | merged | fs/rally-s03-db | Reminder and archive claims require thread_id; claims roll back on row conversion errors. |
| S4 Health and Docker | sol | sonnet | merged | fs/rally-s04-health-docker | Image not built locally (no Docker, no musl gcc). Verify size in CI or S10. |
| S5 /settings | sonnet | sol | merged | fs/rally-s05-settings | Dropped poise required_permissions; runtime check gives the admin message. |
| S6 /event create | sol | sonnet | merged | fs/rally-s06-event-create | Cleans up row, message, and thread on failures after defer. Blank title falls back to "Event". |
| S7 Scheduler | sonnet | sol | merged | fs/rally-s07-scheduler | Thread retry: no locks across Discord calls; error 160004 stores thread_id = message_id. Reminders split at 90 mentions. |
| S8 RSVP and /events | sol | sonnet | merged | fs/rally-s08-rsvp-events | RSVP handler has no unit tests (minor). |
| S9 Manage | sol | sol | merged | fs/rally-s09-manage | Moved to sol (Claude 5h at 77%). Reviewed on sol by user decision (Claude 5h at 88%).  Cancel acks before the DB write; edit rechecks permission on submit. |
| S10 Deploy | orchestrator + human | | todo | | |
