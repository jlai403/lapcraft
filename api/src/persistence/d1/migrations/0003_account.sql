create table account_profile (
  user_id    text not null primary key references "user" ("id") on delete cascade,
  psn        text not null,
  psn_key    text not null,
  updated_at text not null
);

create table account_setting (
  account_id    text not null references "user" ("id") on delete cascade,
  setting_key   text not null,
  setting_value text not null,
  updated_at    text not null,
  primary key (account_id, setting_key)
);
