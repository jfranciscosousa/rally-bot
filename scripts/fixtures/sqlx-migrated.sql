--
-- PostgreSQL database dump
--

\restrict RallySQLxFixture

-- Dumped from database version 18.7
-- Dumped by pg_dump version 18.7

SET statement_timeout = 0;
SET lock_timeout = 0;
SET idle_in_transaction_session_timeout = 0;
SET transaction_timeout = 0;
SET client_encoding = 'UTF8';
SET standard_conforming_strings = on;
SELECT pg_catalog.set_config('search_path', '', false);
SET check_function_bodies = false;
SET xmloption = content;
SET client_min_messages = warning;
SET row_security = off;

--
-- Name: event_status; Type: TYPE; Schema: public; Owner: -
--

CREATE TYPE public.event_status AS ENUM (
    'scheduled',
    'ended',
    'cancelled'
);


--
-- Name: rsvp_status; Type: TYPE; Schema: public; Owner: -
--

CREATE TYPE public.rsvp_status AS ENUM (
    'going',
    'maybe',
    'no'
);


SET default_tablespace = '';

SET default_table_access_method = heap;

--
-- Name: _sqlx_migrations; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public._sqlx_migrations (
    version bigint NOT NULL,
    description text NOT NULL,
    installed_on timestamp with time zone DEFAULT now() NOT NULL,
    success boolean NOT NULL,
    checksum bytea NOT NULL,
    execution_time bigint NOT NULL
);


--
-- Name: events; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.events (
    id bigint NOT NULL,
    guild_id bigint NOT NULL,
    channel_id bigint NOT NULL,
    message_id bigint,
    thread_id bigint,
    creator_id bigint NOT NULL,
    title text NOT NULL,
    description text,
    location text,
    starts_at timestamp with time zone NOT NULL,
    duration_minutes integer,
    tz text NOT NULL,
    reminder_minutes integer,
    status public.event_status DEFAULT 'scheduled'::public.event_status NOT NULL,
    reminded_at timestamp with time zone,
    archived_at timestamp with time zone,
    created_at timestamp with time zone DEFAULT now() NOT NULL,
    updated_at timestamp with time zone DEFAULT now() NOT NULL,
    thread_controls_message_id bigint,
    thread_starter_message_id bigint
);


--
-- Name: events_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.events_id_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: events_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.events_id_seq OWNED BY public.events.id;


--
-- Name: guild_settings; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.guild_settings (
    guild_id bigint NOT NULL,
    events_channel_id bigint,
    default_tz text DEFAULT 'Europe/Lisbon'::text NOT NULL,
    default_reminder_minutes integer DEFAULT 60,
    updated_at timestamp with time zone DEFAULT now() NOT NULL
);


--
-- Name: rsvps; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.rsvps (
    event_id bigint NOT NULL,
    user_id bigint NOT NULL,
    status public.rsvp_status NOT NULL,
    updated_at timestamp with time zone DEFAULT now() NOT NULL
);


--
-- Name: events id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.events ALTER COLUMN id SET DEFAULT nextval('public.events_id_seq'::regclass);


--
-- Data for Name: _sqlx_migrations; Type: TABLE DATA; Schema: public; Owner: -
--

COPY public._sqlx_migrations (version, description, installed_on, success, checksum, execution_time) FROM stdin;
1	init	2026-12-27 12:46:16.08764+00	t	\\xfe81ebf00118acedf42159afd115a38ed0101b64daa72faf8954d19d08110ed37f6e7977adeb3a37244ff03a82cb06d3	6796636
2	thread controls	2026-12-27 12:46:16.09597+00	t	\\xa80bc1e94dd2c2eb949c3880f1d5aca9d9302ca2a2111b2869bc03af79328d34b83d017456aba4b10ecd5ce6b651affb	1794305
3	thread starter	2026-12-27 12:46:16.099177+00	t	\\x76541134c525f7aeb9ecf8fdf093c569c08f8bdf37aced413063898d0de3427e8d4e8aedfa968d59a379cb2cff339aa6	1874312
\.


--
-- Data for Name: events; Type: TABLE DATA; Schema: public; Owner: -
--

COPY public.events (id, guild_id, channel_id, message_id, thread_id, creator_id, title, description, location, starts_at, duration_minutes, tz, reminder_minutes, status, reminded_at, archived_at, created_at, updated_at, thread_controls_message_id, thread_starter_message_id) FROM stdin;
1	101	201	301	401	501	Planning session	Bring notes	Room 4	2030-01-03 12:00:00.123456+00	90	Europe/Lisbon	60	scheduled	\N	\N	2030-01-01 09:00:00+00	2030-01-01 09:00:00+00	601	701
2	101	201	302	402	501	Retrospective	\N	\N	2030-01-01 11:00:00+00	30	Europe/Lisbon	60	ended	2030-01-01 10:00:00+00	2030-01-01 12:30:00+00	2029-12-29 09:00:00+00	2030-01-01 12:30:00+00	602	702
3	102	202	303	\N	502	Cancelled meeting	\N	\N	2030-01-04 18:00:00+00	\N	America/New_York	\N	cancelled	\N	\N	2030-01-01 09:00:00+00	2030-01-02 09:00:00+00	\N	\N
\.


--
-- Data for Name: guild_settings; Type: TABLE DATA; Schema: public; Owner: -
--

COPY public.guild_settings (guild_id, events_channel_id, default_tz, default_reminder_minutes, updated_at) FROM stdin;
101	201	Europe/Lisbon	60	2030-01-01 09:00:00+00
102	\N	America/New_York	\N	2030-01-01 09:00:00+00
\.


--
-- Data for Name: rsvps; Type: TABLE DATA; Schema: public; Owner: -
--

COPY public.rsvps (event_id, user_id, status, updated_at) FROM stdin;
1	801	going	2030-01-01 09:30:00+00
1	802	maybe	2030-01-01 09:31:00+00
2	801	going	2029-12-30 09:00:00+00
3	803	no	2030-01-01 10:00:00+00
\.


--
-- Name: events_id_seq; Type: SEQUENCE SET; Schema: public; Owner: -
--

SELECT pg_catalog.setval('public.events_id_seq', 3, true);


--
-- Name: _sqlx_migrations _sqlx_migrations_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public._sqlx_migrations
    ADD CONSTRAINT _sqlx_migrations_pkey PRIMARY KEY (version);


--
-- Name: events events_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.events
    ADD CONSTRAINT events_pkey PRIMARY KEY (id);


--
-- Name: guild_settings guild_settings_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.guild_settings
    ADD CONSTRAINT guild_settings_pkey PRIMARY KEY (guild_id);


--
-- Name: rsvps rsvps_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.rsvps
    ADD CONSTRAINT rsvps_pkey PRIMARY KEY (event_id, user_id);


--
-- Name: events_due; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX events_due ON public.events USING btree (status, starts_at);


--
-- Name: rsvps rsvps_event_id_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.rsvps
    ADD CONSTRAINT rsvps_event_id_fkey FOREIGN KEY (event_id) REFERENCES public.events(id) ON DELETE CASCADE;


--
-- PostgreSQL database dump complete
--

\unrestrict RallySQLxFixture
