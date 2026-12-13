# Community is a top-level tab, not a library scope

Status: accepted

Community is the app's second top-level tab, between Library and Record. It shows published laps in a search-first feed and is the only place a fetched lap is found. The library keeps showing the laps on this device and nothing else.

The earlier design made Community a second scope inside the library feed. Both feeds group by event and sort by time, so the reuse looked free. It was not. The library reads local files, holds its whole set in memory and refreshes on pull. The community is paged from the server, filtered by a text field and must not be read as part of your library. Hosting both in one screen meant a second loader, a second empty state and a second paging model inside the library's toolbar, and it put other drivers' laps one accidental swipe away from your own.

A tab also matches what the feature is. Publishing is a separate act from reviewing your laps, and the tab is where a driver goes to answer "what has anyone done at Suzuka". The cost is a fourth tab for an install that never signs in. That tab shows one line and a sign-in action, which is the price of the feature being discoverable at all.

## Considered options

**A `Library` / `Community` scope.** Rejected: two data models and two paging rules inside one screen, and a fetched lap would sit among your own laps without the boundary the server needs.

**A screen reached from the library header.** Rejected: the same duplication of the event feed, plus a back stack that returns to the library rather than the board you were paging.

## Consequences

- The bottom bar is `Library · Community · Record · Settings`.
- The community feed is search-first. One field matches track, car, driver and event; the kind tabs stay; sort is fastest or newest.
- A tap fetches the telemetry and opens the ordinary lap player. There is no separate community lap screen and no preview state.
- Publishing lives in the lap's edit sheet, and the tab's `Published` action manages what is already on the server.
- The vocabulary loses `Library scope` and `Community scope`. `Community` stays the set of published laps, and the tab is just where it is shown.
