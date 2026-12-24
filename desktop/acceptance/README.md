# Desktop acceptance corpus

The desktop acceptance tests use a local, ignored corpus of real replays. The corpus is not committed and ordinary CI does not depend on it.

## Required

- `desktop/.test-corpus/seed-laps-1080p.zip` from the public source in `corpus.toml`.
- Archive SHA-256 `1fd97f096eb08a4b1211a25449b29d42e464e83e2dae998a1b7877b8a21ec834`.
- The archive unpacked under `desktop/.test-corpus/seed-laps-1080p/`.
- Paths relative to the repository root, recorded in `corpus.toml`.

The archive has two replays:

| Lap | Size | Frame rate | Codec | Pixel format | Audio | Frames | Duration | SHA-256 |
|---|---|---|---|---|---|---|---|---|
| `seed-suzuka-01` | 1920x1080 | 60000/1001 | hevc | yuv420p | aac stereo, 48000 Hz | 5752 | 95967 ms | `4c0a1b4fdf0dcbc1ad38605ec44bbae730090ffff1c051e9cc51ca3de92f6b67` |
| `seed-suzuka-02` | 1280x720 | 60/1 | hevc | yuv420p | aac stereo, 48000 Hz | 5817 | 96950 ms | `204c7ce6f0c8d347dfaa53be3a203c03dba8966e8006b4684e45bebd0ef31bca` |

Only `seed-suzuka-01` is 1080p. `seed-suzuka-02` is 720p and does not prove HUD sync. Duration is the container duration rounded to the nearest millisecond. Frame rate is the video stream `r_frame_rate`.

## Restore

Download the archive from the source in `corpus.toml` to `desktop/.test-corpus/seed-laps-1080p.zip`, then run:

```sh
sha256sum desktop/.test-corpus/seed-laps-1080p.zip
mkdir -p desktop/.test-corpus/seed-laps-1080p
unzip desktop/.test-corpus/seed-laps-1080p.zip -d desktop/.test-corpus/seed-laps-1080p
```

The SHA-256 must match the value above. Never commit the archive or unpacked clips.

Inspect a clip with:

```sh
ffprobe -v error -show_streams -show_format -of json desktop/.test-corpus/seed-laps-1080p/library/seed-suzuka-01/replay.mp4
```

## Missing corpus

When `desktop/.test-corpus` is absent, acceptance tests skip with a message naming `desktop/.test-corpus` as the missing path. Missing-corpus skips are not failures. Ordinary unit tests and CI use only the public-safe fixtures under `conformance/`.

## Spaces and non-ASCII path

A local copy of `seed-suzuka-01` is kept for the path test at `desktop/.test-corpus/lap craft ü 日本語/clip.mp4`. It probes as 1920x1080 hevc at 60000/1001 and stays ignored.
