-- The driver identity carried by an account. Self-declared, the same as a lap's
-- driver PSN; there is no verification and no uniqueness.
create table account_profile (
  user_id    text not null primary key references "user" ("id") on delete cascade,
  psn        text not null,
  psn_key    text not null,
  updated_at text not null
);

-- Preferences that follow the account across devices. One row per key so two
-- devices changing different settings do not overwrite each other.
create table account_setting (
  account_id    text not null references "user" ("id") on delete cascade,
  setting_key   text not null,
  setting_value text not null,
  updated_at    text not null,
  primary key (account_id, setting_key)
);
