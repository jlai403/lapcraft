# Desktop acceptance checklist for Android #125 and #127

Run these checks on the M5 Pro (macOS) and the Linux T2 before claiming the
reference-machine parity rows complete. Automated coverage lives in the desktop
Rust tests and fake API tests.

## Account-scoped published state and own laps (#125)

- [ ] M5 Pro: publish a captured lap from Account A. Confirm the local lap record is schema v4 with `published.accountId` set to Account A, Library shows `Published`, and Community Yours lists the server lap.
- [ ] M5 Pro: switch to Account B and confirm the same local lap stays in the library with `Published by another account` and only Edit, while Account B cannot see it in Yours.
- [ ] M5 Pro: sign out and confirm the local library, including fetched laps, stays unchanged; delete copy for a published lap still warns that the community copy stays published.
- [ ] M5 Pro: delete the local copy of an own published lap and confirm it stays in Yours with Download; download it and confirm it restores as a captured lap with the published ref and opens without duplicating an existing local copy. Repeat Download and confirm it is idempotent.
- [ ] M5 Pro: confirm a fetched lap replay stays locked until Download replay completes, and a restored own lap without a local replay can download its replay while an unpublished captured lap cannot.
- [ ] M5 Pro: reconcile a legacy published ref without an account id only when its server id appears in the signed-in account's own-laps list; a taken-down ref missing from the list stays bound so Unpublish remains available.
- [ ] M5 Pro: Unpublish deletes the server lap and retires its id while keeping the local lap; removing a fetched lap locally leaves the server copy intact.
- [ ] Linux T2: repeat the account switch, sign-out library preservation, Yours Download restore and replay locking checks.

## Background publish jobs and auto-publish (#127)

- [ ] M5 Pro: start a manual lap publish and close the window while the job is running. Confirm the process keeps the job alive, the lap publishes with its replay, and the next reopened window shows no duplicate success notice or duplicate `lap_published` or `replay_uploaded` analytics.
- [ ] M5 Pro: start a publish job, quit and relaunch before it finishes. Confirm it resumes as queued with the same reserved server lap id and account id and does not create a second server lap.
- [ ] M5 Pro: cancel a replay upload mid-part, retry it, and confirm it resumes from the recorded part offset. Confirm a failed or canceled upload keeps its resume state in `<data_dir>/publish-jobs.json` and resumes after restart.
- [ ] M5 Pro: unpublish or delete a lap while its replay upload is in flight. Confirm the stale upload does not restore upload state or seed it into a later publish for a different server id or account.
- [ ] M5 Pro: confirm publish and telemetry conflicts check server state and continue without duplicating the lap; cancelling a job affects only that job; changing accounts fails a queued job before network.
- [ ] M5 Pro: confirm auto-publish is off by default, a manual publish prompts once to turn it on, Enter turns it on and Escape dismisses it, and a later publish never asks again or writes pending when auto-publish is already on.
- [ ] M5 Pro: confirm auto-publish queues only newly captured laps the owner drove with a track id and telemetry, and replays saved for captured laps published by the active account. Confirm it never queues existing laps or edits, and turning it off cancels automatic jobs only.
- [ ] Linux T2: repeat window close process ownership, restart resume, cancel and resume replay upload, auto-publish prompt and queue rules, and reopen no duplicate notice or analytics checks.
