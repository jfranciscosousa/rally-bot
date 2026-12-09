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
