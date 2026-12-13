# Telemetry is free and the paid lever is a cap

Status: accepted

Publishing, listing, comparing and video are all free for a signed-in account. The only paid lever is a future cap on how many laps an account can hold in the community, and that cap limits new activity rather than removing what already exists.

The reason is cost. A lap's telemetry is about 550 KB and a clip about 3 MB, and R2 charges nothing for egress, so a free community of ten thousand accounts is a few dollars a month. Charging for the thing that makes the network worth joining would suppress the only asset the product has. Video is the expensive part, so it is the part a cap rations, but even that stays affordable at the sizes this app will see.

## Considered options

**Charge for telemetry storage.** Rejected: it costs almost nothing, and it rations the population that gives every board its value.

**Charge for video alone, with no cap.** Rejected: the bill would grow with free users rather than with revenue, with no ceiling to bound a script or an abandoned account.

**Sell leaderboard placement or identity badges.** Rejected: it taxes the community and is trivially reversible.

## Consequences

- Billing is built as an entitlement ledger, but it is not switched on until the cap exists. Until then there is no paid tier at all, and the copy must not promise one.
- The cap grandfathers: it limits new activity and never deletes an existing lap.
- The account endpoint returns no remaining allowance while the cap is absent, so turning it on needs no client release.
- The cap mechanic (a monthly meter or a shelf of held laps) is deliberately undecided.
