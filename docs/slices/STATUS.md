# Slice status

Local repo, no remote. Workers commit on `fs/rally-sNN-<name>` branches. The orchestrator merges into `main`.
Model split: 50% `claude-sonnet-5-5`, 50% `gpt-6.2-sol`. Reviews use the other model.

| Slice | Model | Reviewer | State | Branch | Notes |
|---|---|---|---|---|---|
| S0 Skeleton | sol | sonnet | merged | fs/rally-s00-skeleton | Orchestrator added `ReminderChoice::minutes` and `DiscordActions::add_thread_member`. |
| S1 Time parsing | sonnet | sol | todo | | |
| S2 Render | sol | sonnet | todo | | |
| S3 DB layer | sonnet | sol | todo | | |
| S4 Health and Docker | sol | sonnet | todo | | |
| S5 /settings | sonnet | sol | todo | | |
| S6 /event create | sol | sonnet | todo | | |
| S7 Scheduler | sonnet | sol | todo | | |
| S8 RSVP and /events | sol | sonnet | todo | | |
| S9 Manage | sonnet | sol | todo | | |
| S10 Deploy | orchestrator + human | | todo | | |
