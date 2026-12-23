-- lap_audit is empty in every environment because no application code writes it, so the copy before drop loses no rows.
create table audit_log (
  id               text primary key,
  lap_id           text,
  account_id       text,
  actor_account_id text,
  type             text not null,
  detail           text,
  at               text not null
);

create index audit_log_lap on audit_log(lap_id, at desc);
create index audit_log_account on audit_log(account_id, at desc);
create index audit_log_recent on audit_log(at desc, id desc);

insert into audit_log (id, lap_id, account_id, actor_account_id, type, detail, at)
select
  id,
  lap_id,
  account_id,
  case when actor = 'owner' then account_id else null end,
  case when type = 'relisted' then 'restored' else type end,
  detail,
  at
from lap_audit;

drop table lap_audit;

update laps set clip_key = null, clip_bytes = null where state = 'deleted';

create table account_admin (
  account_id text primary key references "user" ("id") on delete cascade,
  granted_at text not null,
  granted_by text
);

create table account_suspension (
  account_id   text primary key references "user" ("id") on delete cascade,
  reason       text not null,
  suspended_at text not null,
  suspended_by text
);
