# Community Laps: Architecture

**Date:** 2026-12-11
**Status:** Settled design, not implemented. Vocabulary lives in `GLOSSARY.md`; the decisions are `docs/adr/0009` and `docs/adr/0010`.
**Companion:** `docs/superpowers/plans/2026-12-11-community-laps.md` is the phased task list.

## Scope

A driver can publish a lap to a community of signed-in accounts, and fetch someone else's lap to compare against. Everything local keeps working with no account. Generation is unchanged: `.gt7lap` stays v2 and no sample field is added.

## Vocabulary

| Term | Means | Avoid |
|---|---|---|
| Account | The signed-in identity that publishes and fetches. Distinct from Owner. | user, profile |
| Owner | Unchanged. The driver using this install, default for new captures. | account |
| Publish | Sending a lap to the community. | upload, share, sync |
| Published lap | A lap stored on the community server. | cloud lap, shared lap |
| Unpublish | Removing a published lap from the server, permanently. | delete (ambiguous) |
| Fetch | Bringing a published lap onto this device as a reference. | download, import |
| Community | The set of published laps belonging to signed-in accounts. | cloud, backend, network |
| Library | The laps on this device, whether captured here or fetched. | my laps |
| Backup | The library archive zip. Not a cloud feature. | cloud backup |
| Admin | An account allowed to use the admin console and moderate the community. | moderator, staff, superuser |
| Admin console | The signed-in admin interface at `/admin` for laps, accounts, admins and the audit log. | dashboard, back office |
| Take down | Hiding a published lap from community and owner reads while keeping its bytes, until an admin restores it. | hide, shadowban, delete |
| Restore | Returning a taken-down lap to published with its original publication date. | relist, re-publish |
| Suspend | Blocking all API use, revoking sessions and hiding the account's published laps while keeping rows and bytes, until lifted. | ban, disable |
| Audit log | The append-only record of lap, account and admin changes, holding no email or PSN. | history, activity feed |

`Moderation queue` is reserved for the deferred reports feature.

`Sync` keeps its meaning: aligning a clip to its lap. It is never used for this feature.

## Settled decisions

- Laps are device-only by default, unlimited, and nothing leaves without an explicit publish.
- Auto publish is an opt-in setting with a prompt and no default. It publishes listed, and only applies to laps the Owner drove.
- An account is required only for the community.
- The community is account-gated: no public lap pages, no anonymous read, no indexing.
- Publishing is free, listing is free, comparing is free, and video is free within a cap. The paid lever is a cap that arrives later.
- Unpublish deletes the lap from the server and retires its id.
- Takedown is reversible: it hides a published lap and keeps its bytes. Suspension blocks API use and hides the account's laps, and the audit log is append-only with no email or PSN.
- A fetched lap is a library lap: read-only, never auto published, excluded from export.
- Published state is account-scoped: the library stays device-local and unchanged by account, and only the account that published a lap gets its Published state, Yours entry, Unpublish and Upload replay. Yours is a server-backed list of the signed-in account's published laps.
- Comparison scope in v1 is track plus event. Track plus car later.
- Listed requires a non-empty track id, an assigned driver, and a passing check.
- Telemetry is validated server-side on publish. Clips are validated at container level only.
- Better Auth on the same D1 database. Web signs in with passkeys and email OTP. Android signs in with email OTP over a bearer token. Passkeys on Android arrive later with `assetlinks.json`.
- Billing is designed but not switched on until the cap exists.

## System shape

```
Android app ──┐
              ├── https://api.lapcraft.jlai.ca   Worker  lapcraft-api
Web app ──────┘        │  D1  lapcraft-prod         (rows)
                       │  R2  lapcraft-objects-prod (bytes)
              └── https://app.lapcraft.jlai.ca   same Worker, web app assets

https://lapcraft.jlai.ca   Worker lapcraft, marketing static assets
```

Three origins, two Workers. The web app ships with the API Worker, so the marketing site is static-only and the web app and API preview together. The admin console is the first web app route.

## API layering

```
api/src/
  main/            composition root, the only place that wires
    app.ts         Hono route table
    container.ts   adapters -> use cases
  http/            inbound adapter: parse, authorise, map results
    routes/
    dto.ts
    problem.ts
    auth.ts
  application/     orchestration, one entry point per use case
    publish-lap.ts
    unpublish-lap.ts
    set-visibility.ts
    fetch-lap.ts
    browse-community.ts
    own-laps.ts
    report-lap.ts
    moderate-lap.ts
    moderate-account.ts
    manage-admins.ts
    admin-queries.ts
    ports.ts
  domain/          pure. imports nothing outside itself
    refusal.ts     the error contract every context shares
    core/          AccountId, Result, Clock, IdGen (shared kernel)
    community/     lap aggregate, validate, mp4, align, groups, policy
    moderation/    admin roles, suspension, audit types and query ports
    billing/       entitlement, subscription, cap policy
  persistence/     outbound adapter
    d1/lap-repository.ts
    d1/community-queries.ts
    d1/admin-repository.ts
    d1/admin-queries.ts
    d1/row.ts
    r2/object-store.ts
    d1/migrations/
  config/          limits.ts, env.ts
```

Dependency rules, enforced in CI by `bun run lint:boundaries` (`api/tools/boundaries.ts`):

- `domain` imports nothing but itself.
- `application` imports `domain` and ports, never `persistence`.
- `persistence` implements ports, imports `domain`, never `application`.
- `http` imports `application`, never `persistence`.
- `main` imports everything.

Three shapes, never collapsed:

```
LapRow  --row.ts-->  Lap  --dto.ts-->  LapDto
```

## Domain

### Contexts

- `core` is a shared kernel: `AccountId`, `Result`, `Clock`, `IdGen`. Nothing else belongs there. `Refusal` sits beside it at `domain/refusal.ts` because it names `LapState`, and the kernel must not depend on a context.
- `community` owns the lap aggregate, publishing, fetching, takedown and restore transitions, and the board. Reports stay deferred.
- `moderation` owns admin roles, account suspension and the audit log.
- `billing` owns entitlement. Community asks it one question through a port (`canHoldAnotherClip`); it never reads billing tables.

### Aggregate

`Lap` is one aggregate root. Publication state lives inside it, because "is this listable" and "what does it contain" must agree inside one write.

Value objects with smart constructors, so an invalid lap cannot be built:

```
LapTime      positive ms, under 24 h
LapSpan      >= lapTime, from tick deltas
TrackRef     id + label, id required when listed
DriverName   raw + normalised key, non-empty
EventRef     id or manual label, optional
LapState     Draft | Stored | Published | TakenDown | Deleted
TelemetryRef key, sha256, bytes, sampleCount, spanMs
CheckVerdict Ok | Flagged(code, detail)
```

Invariants:

1. `Published` requires a non-empty track id, an assigned driver, and `CheckVerdict.Ok`.
2. `Published` requires a stored telemetry reference.
3. A published lap's telemetry is immutable. Metadata stays editable.
4. Publishing is listed. There is no hidden state on the server: a lap that fails the gate is refused and stays local with its stored telemetry.
5. `TakenDown` is reachable only from `Published`, keeps the lap's telemetry and clip bytes, and is not terminal.
6. `Deleted` is terminal. A later publish mints a new identity.

Transitions return `Result<Lap, Refusal>`:

```
Draft       --store-->          Stored
Stored      --publish-->        Published (refused without track, driver, checked telemetry)
Published   --updateFacts-->    Published
Published   --takeDown-->       TakenDown
TakenDown   --restore-->        Published (keeps publishedAt)
Published   --delete-->         Deleted
TakenDown   --delete-->         Deleted
Draft/Stored --expire 24h-->    Deleted
```

`publish` and `updateFacts` refuse `TakenDown` with `conflict`, and `restore` refuses any state other than `TakenDown`.

### Validation

Pure, in `domain/community/validate.ts`: bytes plus `Policy` in, `CheckVerdict` out. No D1, no R2, no clock. Ordered cheap to expensive, each failure with its own code:

1. size ceiling
2. magic, version, header size, declared length, sample count (same rules as `LapTelemetryCodec.validateHeader`)
3. sample count against span and declared rate
4. `timeNanos` monotonic at ~16.7 ms
5. `currentLapTimeMs` monotonic, terminal value within 100 ms of `lapTimeMs`
6. position-integral distance against speed-integral distance
7. first and last position within a closure radius
8. total distance inside the track's plausible window

Steps 6 and 7 are the strong ones: a forger has to fake speed and position consistently, and match a real circuit length.

A lap that fails still reaches `Stored` and carries the verdict for the app to explain. Publishing refuses a flagged lap with that reason, and the lap stays local.

### Upload normalisation

The server rewrites `timeNanos -= startTickNanos`, sets `startTickNanos = 0` and `endTickNanos = span_ms * 1e6` before storing. A published lap is device-independent; the client maps it back into a `LapRecord` unchanged.

## Application layer

One function per use case, taking a command and its ports:

```ts
type Deps = {
  laps: LapRepository
  queries: CommunityQueries
  objects: ObjectStore
  entitlements: Entitlements
  clock: Clock
  ids: IdGen
}

publishLap(deps, cmd: PublishLap): Promise<Result<LapDto, Refusal>>
```

`Clock` and `IdGen` are ports so transitions are deterministic in tests. Use cases are tested against in-memory fakes.

## Persistence

### Two interfaces per context

- `LapRepository`: `findById`, `save`. Aggregate work only.
- `CommunityQuery`: `browse(...)`, `ownPublished(...)`. Returns board pages straight from SQL. Reads never hydrate a `Lap`.

Rule: a query for display lives in `CommunityQueries`; anything about to be modified comes from `LapRepository`.

### Concurrency

Conditional SQL, not transactions:

```sql
update laps set state = 'published', ...
 where id = ? and owner_id = ? and state = 'stored'
```

Check the affected row count. D1 serialises writes, so this is the concurrency control. A zero count is `conflict`, and the app refetches state rather than retrying blindly.

### Schema

Better Auth owns `user`, `session`, `account`, `passkey`, `verification`.

The account's driver identity and the preferences that follow it live in two small tables. The PSN is self-declared, the same as a lap's driver PSN; there is no verification and no uniqueness. Settings are one row per key so two devices changing different preferences do not overwrite each other.

```sql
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
```

The settings wire format is schema-free but bounded: keys match `[a-z][a-z0-9_.]{0,47}`, values are strings up to 256 characters, at most 64 keys and 16 KB in total. Unknown keys are stored, so a newer client is forward compatible. The app syncs imperial units, haptics, telemetry HUD, default playback speed, chart window, the five replay defaults, open edit after capture, event tags, and library grouping. It never syncs the PS5 address, usage sharing or the internal marker, developer tools, preview empty library, seed and track versions, the Community API address, the GridStats key, or the current tyre/TCS/brake balance.

Sync is a three-way merge. On the first sync a device adopts the account copy and pushes only local values that differ from the defaults. Later syncs push keys changed since the last successful sync, debounced, and adopt the rest. A failed push stays dirty for the next merge. The local `SettingsStore` remains the source of truth for the UI; the account copy is only read and written through `SettingsSync`.

```sql
create table laps (
  id               text primary key,           -- client ULID
  owner_id         text not null references user(id) on delete cascade,
  state            text not null,              -- draft | stored | published | taken_down | deleted
  checked          text not null default 'pending',  -- pending | ok | flagged
  check_note       text,

  lap_time_ms      integer not null,
  span_ms          integer not null,
  sample_rate_hz   integer not null,
  track_id         text not null,
  track_label      text not null,
  car_code         integer not null,
  car_name         text not null,
  driver_psn       text not null,
  driver_psn_key   text not null,
  driver_country   text,                       -- ISO 3166 alpha-2, self-declared
  captured_at      text not null,
  tyre             text,
  tcs              integer,
  brake_balance    integer,
  replay_view      text,
  event_id         text,
  event_kind       text,
  event_label      text,
  event_start_ms   integer,
  event_end_ms     integer,

  telemetry_key    text,
  telemetry_sha256 text,
  telemetry_bytes  integer,
  clip_key         text,
  clip_bytes       integer,

  created_at       text not null,
  published_at     text,
  deleted_at       text,
  updated_at       text not null
);

create index laps_board  on laps(track_id, lap_time_ms, id)
  where state = 'published' and visibility = 'listed';
create index laps_event  on laps(event_id, lap_time_ms, id);
create index laps_owner  on laps(owner_id, published_at desc);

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

-- Append-only accountability log. Not an event stream: no consumers, no replay.
-- billing_events keeps the word "events" because it is a webhook inbox with
-- idempotency, which is a different thing.
-- Replaces lap_audit; the old relisted type is recorded as restored.
-- No foreign keys: rows must outlive a hard-deleted account or lap.
-- detail is JSON holding only an optional reason and note, never an email or PSN.
create table audit_log (
  id               text primary key,
  lap_id           text,
  account_id       text,
  actor_account_id text,             -- acting admin or owner; null for a system action
  type             text not null,    -- published | unpublished | flagged | taken_down | restored | reported | suspended | unsuspended | admin_granted | admin_revoked
  detail           text,
  at               text not null
);

create index audit_log_lap     on audit_log(lap_id, at desc);
create index audit_log_account on audit_log(account_id, at desc);
create index audit_log_recent  on audit_log(at desc, id desc);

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
```

`account_admin` stores roles and never introduces a second login system. `account_suspension` stores an active suspension with its reason, timestamp and acting admin, and suspending also revokes that account's sessions. Both cascade when the account is erased. `audit_log` rows do not cascade: reads keep plain account ids and join for an email, which is null after erasure. The moderation migration copies any `lap_audit` rows into `audit_log` and drops `lap_audit`, mapping `relisted` to `restored`.

### Soft delete

Unpublish is a three-step sequence, ordered so the invisible failure is the recoverable one:

```sql
update laps set state = 'deleted', deleted_at = ? where id = ? and owner_id = ? and state in ('published', 'taken_down');
-- delete objects 'accounts/{accountId}/laps/{id}/telemetry.gt7lap'
update laps set telemetry_key = null, driver_psn = '', driver_psn_key = '' where id = ?;  -- tombstone
```

The owner can unpublish a `taken_down` lap as well as a `published` one. A takedown hides the lap and keeps its bytes; owner unpublish still deletes the bytes and tombstones the row.

The soft-deleted row is the work item. The sweep is `state = 'deleted' and telemetry_key is not null`. Once cleared, the row is a tombstone under 200 bytes with no personal data.

`DELETE /v1/me` hard-deletes rows, tombstones included, and deletes their R2 prefixes.

### R2

```
accounts/{accountId}/laps/{id}/telemetry.gt7lap    immutable, ETag = sha256
accounts/{accountId}/laps/{id}/clip.mp4            the driver's own replay, as their settings produced it
```

Not content-addressed: cross-account dedupe saves bytes that are not scarce, and it complicates erasure.

A clip is uploaded after the lap is published, in 8 MiB parts through the Worker's R2 binding, so no request approaches the zone's 100 MB body limit. The parts are invisible until they are assembled, so the container check runs on the finished object: it must open with an MP4 `ftyp` box and sit under the size ceiling. A refusal deletes the object and leaves the lap published without a clip. Codec and duration checks are deliberately absent for now; a moov box may sit at the end of a capture, and refusing a valid replay is worse than accepting one the player will not open. The ceilings are 500 MB per clip and 2 GB per account, summed over `clip_bytes`. Unpublishing deletes the object with the telemetry.

## HTTP

### Endpoints

| Method | Path | Purpose |
|---|---|---|
| GET | `/v1/health` | anonymous liveness |
| POST | `/api/auth/*` | Better Auth |
| GET | `/v1/me` | account id, email, and PSN |
| PUT | `/v1/me` | set or clear the PSN (`{ psn: string \| null }`) |
| GET | `/v1/me/settings` | the account's synced preferences |
| GET | `/v1/me/laps` | the caller's own published laps, newest first |
| PUT | `/v1/me/settings` | merge preference keys and return the full set |
| POST | `/v1/laps` | create draft, returns `{id}` |
| PUT | `/v1/laps/{id}/telemetry` | `application/octet-stream`, validate and store |
| POST | `/v1/laps/{id}/clip` | begin a multipart clip upload |
| PUT | `/v1/laps/{id}/clip/parts/{n}` | one part, 8 MiB, retried on its own |
| POST | `/v1/laps/{id}/clip/complete` | assemble, check the container, attach |
| POST | `/v1/laps/{id}/publish` | publish listed; refused without track, driver, or checked telemetry |
| DELETE | `/v1/laps/{id}` | unpublish, or clean up a draft |
| GET | `/v1/laps/{id}` | metadata |
| GET | `/v1/laps/{id}/telemetry` | bytes, ETag, immutable |
| GET | `/v1/laps/{id}/clip` | the clip, for a signed-in account |
| GET | `/v1/community/laps` | the board: listed published laps, filtered and paged |
| POST | `/v1/laps/{id}/report` | report a lap or a handle |
| DELETE | `/v1/me` | erasure |
| GET | `/v1/admin/overview` | counts, byte totals, verdict buckets and recent audit |
| GET | `/v1/admin/laps` | search and page laps by query and state |
| GET | `/v1/admin/laps/{id}` | lap detail with owner, check, telemetry, clip metadata and audit |
| GET | `/v1/admin/laps/{id}/telemetry` | telemetry bytes for an admin, including a taken-down lap |
| GET | `/v1/admin/laps/{id}/clip` | clip bytes for an admin, including a taken-down lap |
| POST | `/v1/admin/laps/{id}/take-down` | hide a published lap, keeping its bytes |
| POST | `/v1/admin/laps/{id}/restore` | return a taken-down lap to published |
| GET | `/v1/admin/accounts` | search and page accounts |
| GET | `/v1/admin/accounts/{id}` | account detail with suspension, laps and audit |
| POST | `/v1/admin/accounts/{id}/suspend` | block API use, revoke sessions and hide laps |
| POST | `/v1/admin/accounts/{id}/unsuspend` | lift a suspension |
| GET | `/v1/admin/admins` | list admins with grant metadata |
| POST | `/v1/admin/admins` | grant admin to an account by email |
| DELETE | `/v1/admin/admins/{accountId}` | revoke an admin, refusing the last active admin |
| GET | `/v1/admin/audit` | filter and page the audit log |

Admin routes are guarded by a server-side admin check. A signed-out caller gets `unauthorized` (401); a signed-in non-admin gets `not_found` (404) so the routes are not disclosed. A suspended account calling any `/v1/*` route other than `/v1/health` gets `account_suspended` (403). Admin responses use `Cache-Control: no-store`, and malformed filters, states, cursors or limits return `invalid_request`.

Two calls to publish: metadata as JSON, then raw telemetry bytes. Telemetry goes in one `PUT`, because a lap is under 5 MB. Clips are larger and use a multipart upload through the Worker's R2 binding, so a failed part retries on its own and no request approaches the zone's 100 MB body limit.

### Caching

- Telemetry: `ETag: sha256`, `Cache-Control: private, max-age=31536000, immutable`.
- Metadata and every JSON response: `no-store`.

### Pagination

Keyset on `(lap_time_ms, id)` for the board, `(published_at, id)` for an account's list. No offsets.

### The board

```
GET /v1/community/laps?q=&kind=&track=&car=&sort=fastest|newest&cursor=
```

`q` matches the track label, car name, driver PSN and event label, case-insensitively. `kind` is `daily`, `time-trial`, `championship` or absent. `track` and `car` are exact. The caller's own laps, unpublished laps, deleted laps and rows without telemetry are excluded.

```ts
type BoardPage = {
  laps: Array<{
    id: string
    lapTimeMs: number
    trackId: string
    trackLabel: string
    carName: string
    driverPsnId: string | null
    driverCountry: string | null
    createdAt: string
    publishedAt: string | null
    event: { id: string; kind: 'daily' | 'time-trial' | 'championship'; label: string; startMs: number | null; endMs: number | null } | null
    hasClip: boolean
  }>
  next: string | null
}
```

The cursor is opaque to the client and carries its sort, so a cursor from one sort is refused rather than silently reinterpreted. The feed groups rows by event in first-appearance order, so a page boundary can split a group.

### Own published laps

```
GET /v1/me/laps?cursor=&limit=
```

Implemented by the `listOwnLaps` use case over the `CommunityQuery.ownPublished` query. The response is `{ laps: BoardLapDto[], next: string | null }`, newest first. The opaque cursor is `<publishedAt>~<id>`, `limit` is 1..50 and defaults to 30. Deleted, taken-down, non-published and suspended-owner rows are excluded. The board query keeps excluding the caller's own laps.

### Errors

`application/problem+json` with a stable `code`. The app depends on `code` and never renders `detail`.

```ts
type Refusal =
  | { code: 'unauthorized' }
  | { code: 'not_found' }
  | { code: 'invalid_request'; fields: FieldIssue[] }
  | { code: 'bad_telemetry'; reason: TelemetryRefusal }
  | { code: 'bad_clip'; reason: 'bad_container' }
  | { code: 'quota_exceeded' }
  | { code: 'track_required_for_listing' }
  | { code: 'driver_required_for_listing' }
  | { code: 'not_checked' }
  | { code: 'conflict'; current: LapState }
  | { code: 'account_suspended' }
  | { code: 'last_admin' }
  | { code: 'cannot_suspend_self' }
  | { code: 'not_entitled'; action: 'clip_upload' | 'clip_fetch' }
  | { code: 'rate_limited'; retryAfterSec: number }
```

| code | status |
|---|---|
| `unauthorized` | 401 |
| `not_found` | 404 |
| `account_suspended` | 403 |
| `invalid_request` | 400 |
| `bad_telemetry`, `track_required_for_listing`, `driver_required_for_listing` | 422 |
| `not_checked`, `conflict` | 409 |
| `last_admin`, `cannot_suspend_self` | 409 |
| `bad_clip` | 422 |
| `quota_exceeded` | 409 |
| `not_entitled` | 402 |
| `rate_limited` | 429 |
| unhandled | 500, `code: internal`, no detail |

Rules:

- Expected outcomes never throw. A caught exception is always a 500.
- A missing or invalid session is `unauthorized`. Everything else the caller may not see returns `not_found`, not `forbidden`, so ids do not leak existence.
- Codes are additive: an unknown code falls back to one generic sentence in the app.

## Deployment

| Thing | Name |
|---|---|
| Worker (site) | `lapcraft`, custom domain `lapcraft.jlai.ca` |
| Worker (api and web) | `lapcraft-api`, custom domains `api.lapcraft.jlai.ca` and `app.lapcraft.jlai.ca`, `workers_dev: false` |
| Worker (preview api and web) | `lapcraft-api-preview`, custom domains `preview.api.lapcraft.jlai.ca` and `preview.app.lapcraft.jlai.ca` |
| D1 | `lapcraft-prod`, `lapcraft-preview` |
| R2 | `lapcraft-objects-prod`, `lapcraft-objects-preview` |
| Cron | draft expiry and deletion sweep on `lapcraft-api` |
| Rate limits | Cloudflare rules on the API host |

- GitHub environment `website` for the site Worker; `preview` and `prod` environments with a narrower Cloudflare token for the API and web Worker. Each API environment holds `CLOUDFLARE_API_TOKEN`, `CLOUDFLARE_ACCOUNT_ID`, `BETTER_AUTH_SECRET`, and `RESEND_API_KEY`.
- Environment values are declared once in `api/.env.schema`, with local values in `api/.env.local` (git-ignored). Varlock validates types and required values before the Worker starts, and `varlock-wrangler` injects the same schema into local dev. The committed schema is provider-neutral: `RESEND_API_KEY` is an optional sensitive variable, and an optional git-ignored `api/.env.local.schema`, imported when present, can register local secret providers. Locally it uses the 1Password plugin to resolve `RESEND_API_KEY` from `op://lapcraft/resend api/api_key` through a service account token (`OP_TOKEN`) in `.env.local`, so the key itself is never stored locally; CI overrides the key with a placeholder. Auth values come from the deploy job env or local `.env.local`, not `ENVIRONMENT` checks: `AUTH_TRUSTED_ORIGINS` (no localhost in preview or production), `OTP_DELIVERY` (`resend` there, `log` locally), `PASSKEYS_ENABLED` and `BETTER_AUTH_URL`, resolved by `resolveAuthConfig` in `src/main/auth.ts`. `resend` fails loudly without `RESEND_API_KEY`; `log` prints the code as `[otp] <email> <code>`.
- Deploy commands are `bun run deploy:preview` (`varlock-wrangler deploy --env preview`) and `bun run deploy` (`varlock-wrangler deploy --env=""`); both upload schema vars, secrets and `api/assets` staged from `web/build` from the job environment.
- Preview at `preview.api.lapcraft.jlai.ca` and `preview.app.lapcraft.jlai.ca` with passkeys **off**, because a shared RP ID would mix preview passkeys into production password-manager entries. Merge to `main` runs migrations against `lapcraft-preview` (`--env preview`), builds `web/` with the preview API URL and deploys `lapcraft-api-preview`. A `v*` release tag runs migrations against `lapcraft-prod`, builds `web/` with the production API URL and deploys `lapcraft-api`; `workflow_dispatch` from `main` remains as the manual fallback. PRs verify API and web tests only and never deploy.
- The D1 databases `lapcraft-prod` and `lapcraft-preview` have their ids in `api/wrangler.jsonc`; the R2 buckets are `lapcraft-objects-prod` and `lapcraft-objects-preview`.
- Worker deployment is the first deploy of a new Worker; Cloudflare's token needs Workers Admin at account scope to create `lapcraft-api-preview` and DNS/custom-domain permission to attach `app.lapcraft.jlai.ca` and `preview.app.lapcraft.jlai.ca` to the API Workers. Detach `app.lapcraft.jlai.ca` from the `lapcraft` site Worker first.
- Workers Paid for the API: the free CPU limit is a coin flip for a 550 KB parse plus session handling.
- Pipeline: PR runs API and web tests only. Merge to main deploys preview. A `v*` release tag (or manual dispatch from `main`) deploys production. Migrations are forward-only and run before the code deploy. CI rejects destructive SQL unless the migration opts in explicitly.
- The Android client tolerates an older API because `/v1` is additive, so Android and API deploys are independent; the web app and API deploy together.

## Android client

```
android/
  core/            unchanged domain
  community/       new, pure JVM, depends on :core
    api/           CommunityApi, DTOs, HttpCommunityApi
    publish/       PublishLap
    fetch/         FetchLap, materialises into LapStore
    links/         link parsing
    test/          in-memory fakes
  app/             Compose, Keystore token store, screens
```

- `:core` gains no networking and no Android.
- `:community` has no Android and no Compose. `HttpURLConnection` and kotlinx.serialization, as with GridStats.
- `:app` supplies the token through a `TokenProvider` port.
- `:app` shows the community in its own tab, between Library and Record. The tab is search-first and paged; the library keeps showing only local laps.
- `LapRecord.schemaVersion = 4` adds `published.accountId` to `PublishedRef` (id, state, visibility, publishedAt, accountId). Readers tolerate v2 and v3.
- **Capabilities are computed once**, in `:core`, as `LapSummary.actions` derived from `origin` and publish state for the signed-in account. A fetched lap yields no `Publish` and no `Edit`. A lap published by another account yields only `Edit`. Screens and the edit sheet read that set instead of testing `origin`.

## Testing

- `domain/`: plain Vitest, no runtime. Bytes and policy in, verdict out.
- `application/`: use cases against in-memory fakes of the ports.
- `persistence/`: `@cloudflare/vitest-plugin` against local D1 and R2, asserting SQL and row mapping.
- `http/`: a few route tests asserting status and `code` only.
- One end-to-end script against staging: publish a known lap, fetch it, assert the bytes round-trip identically.
- Android: `:community` tested on the JVM with a fake `CommunityApi`; `:app` tested with `runComposeUiTest(effectContext = StandardTestDispatcher())` where effects hop to IO.

## Phases

1. Publish and fetch by link, in the app. Telemetry only.
2. `Community` scope and the board, with listing gates and reports.
3. Web reader: passkeys, browse, server-computed comparison series.
4. Clips end to end.
5. Entitlement ledger, the cap, Stripe, Play Billing.

Phases 1 to 4 earn nothing, because the paid lever is the cap in phase 5.

## Deferred

- The cap mechanics: monthly meter or shelf, and the number.
- Comparison scope for network references: track plus car instead of track plus event.
- Clip ceilings and retention.
- Passkeys on Android, which needs `assetlinks.json` and a native WebAuthn origin spike.
- Reports and the reports queue wait; the admin console for laps, accounts, admins and the audit log is implemented by `docs/superpowers/plans/2026-12-21-admin-console.md`.
