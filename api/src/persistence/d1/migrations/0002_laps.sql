create table laps (
  id                 text primary key,
  owner_id           text not null references user(id) on delete cascade,
  state              text not null,
  visibility         text not null,
  checked            text not null default 'pending',
  check_reason       text,
  check_note         text,

  lap_time_ms        integer not null,
  span_ms            integer not null,
  sample_rate_hz     integer not null,
  track_id           text not null,
  track_label        text not null,
  car_code           integer not null,
  car_name           text not null,
  driver_psn         text not null default '',
  driver_psn_key     text not null default '',
  captured_at        text not null,
  tyre               text,
  tcs                integer,
  brake_balance      integer,

  event_id           text,
  event_kind         text,
  event_label        text,
  event_start_ms     integer,
  event_end_ms       integer,

  telemetry_key      text,
  telemetry_sha256   text,
  telemetry_bytes    integer,
  telemetry_samples  integer,
  telemetry_rate_hz  integer,
  clip_key           text,
  clip_bytes         integer,

  created_at         text not null,
  published_at       text,
  deleted_at         text,
  updated_at         text not null
);

create index laps_board on laps(track_id, lap_time_ms, id)
  where state = 'published' and visibility = 'listed';
create index laps_event on laps(event_id, lap_time_ms, id);
create index laps_owner on laps(owner_id, published_at desc);

create table fetches (
  account_id text not null references user(id) on delete cascade,
  lap_id     text not null references laps(id) on delete cascade,
  fetched_at text not null,
  primary key (account_id, lap_id)
);

create table reports (
  id         text primary key,
  lap_id     text not null references laps(id) on delete cascade,
  account_id text references user(id) on delete set null,
  reason     text not null,
  note       text,
  created_at text not null
);

-- Append-only accountability log. No consumers, no replay.
create table lap_audit (
  id         text primary key,
  lap_id     text not null,
  account_id text,
  actor      text not null,
  type       text not null,
  detail     text,
  at         text not null
);
