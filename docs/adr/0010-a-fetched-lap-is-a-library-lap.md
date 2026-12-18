# A fetched lap is a library lap, and it is never exported

Status: accepted

A lap fetched from the community is written as an ordinary lap directory, with its metadata and telemetry and no clip. Every existing screen reads it without knowing where it came from: the player, the compare screen, the filters, the charts and the map.

The alternative was a separate store, or a cache that only the compare screen reads. That would have duplicated the lap model and left the library unable to show a reference the driver is actively using.

## Considered options

**A separate references store.** Rejected: a second path for the same shape, and the library would lie about what it holds.

**A cache with no metadata.** Rejected: the compare screen needs a driver, a car and a track to scope the comparison correctly.

## Consequences

- The lap record carries an origin, captured or fetched, and a fetched lap derives no publish and no edit action.
- A fetched lap is never auto published. It is not the account's to share.
- The library archive skips fetched laps. Otherwise one zip would carry someone else's telemetry out of the account gate.
- Removing a fetched lap from the device is a local delete and nothing else; it never unpublishes anything.
