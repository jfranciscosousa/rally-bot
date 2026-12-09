# Slice status

Local repo, no remote. Workers commit on `fs/rally-sNN-<name>` branches. The orchestrator merges into `main`.
Model split: 50% `claude-sonnet-5-5`, 50% `gpt-6.2-sol`. Reviews use the other model.

| Slice | Model | Reviewer | State | Branch | Notes |
|---|---|---|---|---|---|
| S0 Skeleton | sol | sonnet | merged | fs/rally-s00-skeleton | Orchestrator added `ReminderChoice::minutes` and `DiscordActions::add_thread_member`. |
| S1 Time parsing | sonnet | sol | merged | fs/rally-s01-timeparse | Rejects explicit zones; lowercases input (interim panics on uppercase AM/PM). "in N hours" uses wall-clock time across DST. |
| S2 Render | sol | sonnet | merged | fs/rally-s02-render | |
| S3 DB layer | sonnet | sol | merged | fs/rally-s03-db | Reminder and archive claims require thread_id; claims roll back on row conversion errors. |
| S4 Health and Docker | sol | sonnet | in progress | fs/rally-s04-health-docker | |
| S5 /settings | sonnet | sol | todo | | |
| S6 /event create | sol | sonnet | todo | | |
| S7 Scheduler | sonnet | sol | todo | | |
| S8 RSVP and /events | sol | sonnet | todo | | |
| S9 Manage | sonnet | sol | todo | | |
| S10 Deploy | orchestrator + human | | todo | | |
