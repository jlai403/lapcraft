# Third-party notices

## LapCraft

LapCraft is licensed under the GNU General Public License version 3 only
(GPL-3.0-only). The full licence text is in `LICENSE` and ships inside desktop
packages.

## GT7 track signatures

`android/app/src/main/assets/track-signatures.json` and
`desktop/crates/lapcraft-app/assets/track-signatures.json` are derived from the
track signature data in [jbhoorasingh/gt7-datalogger-track-data](https://github.com/jbhoorasingh/gt7-datalogger-track-data),
which is dedicated to the public domain under **CC0 1.0 Universal**.

The bundled file keeps the signature fields (`official_id`, `official_name`, `length_m`,
`min_x`, `max_x`, `min_z`, `max_z`), the racing line (`path`, thinned to a point every 20 m in
driving order) and the reverse configuration (`reverse`). The circuit names are factual metadata
about Gran Turismo 7, a product of Polyphony Digital / Sony Interactive Entertainment, included
for identification only. This project is not affiliated with or endorsed by either.

The racing-line fixture in `android/app/src/test/resources/road-atlanta-line.json` is a thinned copy of
the Road Atlanta capture published by
[zetetos/gt-telemetry](https://github.com/zetetos/gt-telemetry), used under the MIT licence.

Source: <https://github.com/jbhoorasingh/gt7-datalogger/blob/main/backend/app/data/track-signatures.json>

## GT GridStats and Gran Turismo 7 data sources

Driver profiles, DR and SR ratings, Daily Race and Time Trial event data, and
the car catalogue are provided by [GT GridStats](https://gt-gridstats.com).
`android/app/src/main/assets/car-catalog.json` and
`desktop/crates/lapcraft-app/assets/car-catalog.json` contain the bundled car
name catalogue generated from GT GridStats. The GridStats API key is
optional and supplied by the user. Android stores it in the app-private
`DriverProfileStore` preferences under the `gridstats_api_key` key; desktop
stores it in the system credential store (macOS Keychain, Linux Secret
Service) under the `gridstats-api-key` entry, or keeps it in memory for the
session when that store is unavailable. It is never written to settings,
archives, logs, diagnostics or analytics. Use of GT GridStats data is subject
to GT GridStats terms.

The official [Gran Turismo 7 site](https://www.gran-turismo.com) provides the
World Series championship schedule used by optional event tags.

LapCraft is an independent project, not affiliated with GT GridStats,
Polyphony Digital or Sony Interactive Entertainment. Circuit and car names
are factual metadata included for identification only.

## Desktop FFmpeg

LapCraft desktop uses FFmpeg 7.1.1 for probe, decode, trim and encode. The
pinned source is <https://ffmpeg.org/releases/ffmpeg-7.1.1.tar.xz>. The macOS
build configuration is in `desktop/scripts/build-ffmpeg-macos.sh`; it disables
GPL components and builds the shared libraries under the LGPL 2.1 or later,
with the licence text copied into the app bundle.

Linux AppImage builds bundle the shared `libavcodec`, `libavformat`,
`libavutil`, `libswscale` and `libswresample` libraries and their non-base
shared-library dependencies inside the image. The packaging script resolves
the dependency closure with `ldd`, excluding glibc, the dynamic loader and
core libc companion libraries. The licence of those libraries follows the
distribution FFmpeg build they come from; builds with GPL components are GPL
2.0 or later, compatible with LapCraft's GPL-3.0-only licence. The packaging
scripts copy the FFmpeg licence texts from the build prefix or distribution
files into the package.

FFmpeg licence texts and source information ship with the desktop packages
in `Resources/licenses` on macOS and `usr/share/doc/lapcraft/licenses` in the
Linux AppImage.

## Desktop fonts

Geist and Geist Mono are used under the SIL Open Font License 1.1. The licence
text is in `licenses/Geist-OFL.txt` and ships in `Resources/licenses` on macOS
and `usr/share/doc/lapcraft/licenses` in the Linux AppImage.

## Desktop Rust crates

The desktop workspace depends directly on the following crates, and
`ffmpeg-next` pulls in the transitive FFmpeg binding crate `ffmpeg-sys-next`.
Versions and transitive dependencies are pinned in `desktop/Cargo.lock`; each
crate keeps its own licence.

| Crate | Licence |
| --- | --- |
| `base64` | MIT OR Apache-2.0 |
| `cpal` | Apache-2.0 |
| `ffmpeg-next` | WTFPL |
| `ffmpeg-sys-next` (transitive via `ffmpeg-next`) | WTFPL |
| `gpui` | Apache-2.0 |
| `gpui_platform` | Apache-2.0 |
| `image` | MIT OR Apache-2.0 |
| `keyring` | MIT OR Apache-2.0 |
| `libc` | MIT OR Apache-2.0 |
| `objc2` | MIT |
| `objc2-app-kit` | Zlib OR Apache-2.0 OR MIT |
| `objc2-core-foundation` | Zlib OR Apache-2.0 OR MIT |
| `objc2-foundation` | MIT |
| `ring` | Apache-2.0 AND ISC |
| `semver` | MIT OR Apache-2.0 |
| `serde` | MIT OR Apache-2.0 |
| `serde_json` | MIT OR Apache-2.0 |
| `sha2` | MIT OR Apache-2.0 |
| `thiserror` | MIT OR Apache-2.0 |
| `time` | MIT OR Apache-2.0 |
| `ureq` | MIT OR Apache-2.0 |
| `uuid` | Apache-2.0 OR MIT |
| `zip` | MIT |

This notice, the LapCraft licence, the font licence and the FFmpeg licence
texts are copied into desktop packages. Full source for LapCraft is available
at <https://github.com/jlai403/lapcraft>.

## Blood

LapCraft links the Blood compiler runtime and standard library from
<https://github.com/anomalyco/blood>, pinned at 0.0.25. Blood is licensed under
the MIT licence. The `blood/` workspace packages and their tests are part of
this repository under GPL-3.0-only.
