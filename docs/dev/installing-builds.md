# Installing a build

## Phone builds

Three packages exist, and they install side by side:

- `io.github.jlai403.lapcraft` (stable)
- `io.github.jlai403.lapcraft.preview` (preview)
- `io.github.jlai403.lapcraft.debug` (debug, amber DEBUG icon, `-debug` version suffix)

Check which one is installed and which version:

```sh
adb shell dumpsys package io.github.jlai403.lapcraft.debug 2>/dev/null | grep -iE "versionCode|versionName" | head
adb shell dumpsys package io.github.jlai403.lapcraft.preview 2>/dev/null | grep -iE "versionCode|versionName" | head
adb shell dumpsys package io.github.jlai403.lapcraft 2>/dev/null | grep -iE "versionCode|versionName" | head
```

## Debug package

Debug has its own package id `io.github.jlai403.lapcraft.debug` and version suffix `-debug`, so it installs beside stable and preview. Release builds are signed with a private key held only in the GitHub `android` environment, so do not try to build a signed release APK locally.

## Where a release APK comes from

- Preview: `https://github.com/jlai403/lapcraft/releases/download/preview-latest/LapCraft-preview.apk`
- Stable: `https://github.com/jlai403/lapcraft/releases/latest/download/LapCraft.apk`
- A per-build tag (for example `v0.2.393`) also carries `LapCraft-preview.apk`, so an Obtainium config pinned to a tag keeps resolving after promotion.

Preview is not built on PRs: the `android-preview` job is `skipping` there. Only pushes to `main` publish `preview-latest`.

## Serving a local debug build

```sh
python3 tools/apk-server.py
```

The server prints the file, versionCode, versionName and URL (default `http://0.0.0.0:8080/app-debug.apk`) and serves `android/app/build/outputs/apk/debug/app-debug.apk` with `application/vnd.android.package-archive`, `Cache-Control: no-store, must-revalidate`, an `ETag` and byte-range support. Obtainium refetches instead of reusing a cached APK. Pass `--apk PATH`, `--port N` or `--bind ADDR` to override the defaults.

## "I do not see the change I expected"

1. Confirm the installed `versionCode` moved. If it did not, you are looking at a stale install.
2. Uninstall and reinstall. Export the library first, since uninstalling clears `filesDir`.
3. Check that you installed the package you think you did. The stable, preview and debug packages install side by side and have different labels and icons.
4. Obtainium configs pinned to a per-build tag keep resolving after promotion, but only the `releases/latest/download/LapCraft.apk` link tracks the stable release.

## Desktop builds

### Channels and identities

Preview and stable are separate builds and install side by side. They never share laps, settings, account sessions or updates, and a build cannot switch channel in Settings.

| | Preview | Stable |
| --- | --- | --- |
| Display name | `LapCraft Preview` | `LapCraft` |
| App ID | `io.github.jlai403.lapcraft.preview` | `io.github.jlai403.lapcraft` |
| macOS data folder | `~/Library/Application Support/io.github.jlai403.lapcraft.preview` | `~/Library/Application Support/io.github.jlai403.lapcraft` |
| Linux data / config / cache | `~/.local/share/lapcraft-preview`, `~/.config/lapcraft-preview`, `~/.cache/lapcraft-preview` | `~/.local/share/lapcraft`, `~/.config/lapcraft`, `~/.cache/lapcraft` |
| Community API | `https://preview.api.lapcraft.jlai.ca` | `https://api.lapcraft.jlai.ca` |
| Update feed | `https://github.com/jlai403/lapcraft/releases/download/preview-latest/desktop-latest-macos-aarch64.json` or `desktop-latest-linux-x86_64.json` | `https://github.com/jlai403/lapcraft/releases/download/desktop-stable/desktop-latest-macos-aarch64.json` or `desktop-latest-linux-x86_64.json` |
| macOS package | `LapCraft-Preview.dmg` | `LapCraft.dmg` |
| Linux package | `LapCraft-Preview-x86_64.AppImage` | `LapCraft-x86_64.AppImage`, stable-only AUR package |

About in the app shows the actual Version, Channel, Build identity and Data folder. The build number comes from `LAPCRAFT_BUILD_NUMBER` (the commit count in CI). To confirm the macOS identity of an installed app:

```sh
defaults read "/Applications/LapCraft Preview.app/Contents/Info" CFBundleIdentifier
defaults read "/Applications/LapCraft Preview.app/Contents/Info" CFBundleShortVersionString
codesign -dv --verbose=2 "/Applications/LapCraft Preview.app"
```

Use `/Applications/LapCraft.app` for the stable build. CI signs both channels with the project certificate; local packages use ad-hoc signing when no identity is set. The app is not notarized.

### macOS first launch and Gatekeeper

The DMG is signed with the project self-signed certificate, not a Developer ID, and is not notarized. Allow the first launch without turning off Gatekeeper for anything else:

1. Open the DMG and drag the named app (`LapCraft Preview` or `LapCraft`) to Applications.
2. Open the app once. macOS blocks the first launch.
3. Open System Settings, go to Privacy & Security, and choose Open Anyway for that app.
4. Open the app again.

Never disable Gatekeeper globally. Open Anyway allows only this app and keeps Gatekeeper on for everything else. Do not remove quarantine flags from other apps.

First run explains local-first use: laps stay on this Mac, no account is required, and usage analytics and crash reports stay off until you opt in. The PS5 address is only needed when you connect from Record and is set in Settings. Update prompts show the version and release notes before installing, verify the pinned EdDSA key, channel and version, and leave the installed app runnable if verification or installation fails.

### Linux AppImage and AUR

Download `LapCraft-x86_64.AppImage` for stable or `LapCraft-Preview-x86_64.AppImage` for preview:

```sh
chmod +x LapCraft-x86_64.AppImage
./LapCraft-x86_64.AppImage
```

The AppImage replaces its own file atomically only after verification. The AUR package is stable-only and package-manager owned. When LapCraft runs from an AUR install (no `APPIMAGE` environment variable, or `LAPCRAFT_PACKAGE_MANAGER=AUR`), it reports that updates come from AUR and never replaces its own files. Update through the package manager.

The AppImage packaging script accepts the channel and pinned update public key and can mark a package-managed build for acceptance. Build and package preview and stable separately; the scripts read the binary's build info and reject a mismatched channel, version, build number or update public key:

```sh
cd desktop
LAPCRAFT_CHANNEL=preview LAPCRAFT_BUILD_NUMBER=393 \
LAPCRAFT_UPDATE_PUBLIC_KEY="$KEY" \
cargo build --release -p lapcraft
cd ..

./desktop/scripts/package-linux-appimage.sh \
  desktop/target/release/lapcraft 0.1.0 393 desktop/dist \
  docs/branding/ic_launcher_playstore.png preview "$KEY"

cd desktop
LAPCRAFT_CHANNEL=stable LAPCRAFT_BUILD_NUMBER=393 \
LAPCRAFT_UPDATE_PUBLIC_KEY="$KEY" \
cargo build --release -p lapcraft
cd ..

LAPCRAFT_PACKAGE_MANAGER=AUR \
./desktop/scripts/package-linux-appimage.sh \
  desktop/target/release/lapcraft 0.1.0 393 desktop/dist \
  docs/branding/ic_launcher_playstore.png stable "$KEY"
```

`package-linux-appimage.sh` bundles the `libav*` and `libsw*` shared libraries from `FFMPEG_LIB_DIR` or `$FFMPEG_PREFIX/lib` and resolves their non-base `ldd` dependency closure into the AppImage, excluding glibc, the dynamic loader, vdso and core libc companion libraries (`libc`, `libm`, `libdl`, `libpthread`, `librt`, `libresolv`, `libutil`, `libnsl`, `libanl`). The supported Linux base is Ubuntu 24.04 or newer, Debian 13 or newer, current Fedora and Arch/Omarchy, and acceptance on the T2 Omarchy machine still checks execution. The script embeds notices and licences and writes `BUILD-INFO.txt`. `package-macos.sh` accepts the same channel and key arguments, embeds `Resources/THIRD_PARTY_NOTICES.md`, `LICENSE`, `Resources/licenses` and `BUILD-INFO.txt`, and emits `LapCraft.dmg` or `LapCraft-Preview.dmg`. Both scripts require a pinned key for stable builds, decode it with `base64 --decode` or `base64 -d` and require exactly 32 bytes, derive the feed URL from the channel, and run the binary with `--build-info` to reject a binary whose compiled channel, version, build number or public key differs from the package arguments. For cross-compiled macOS binaries that cannot run on the packaging host, the scripts read the same embedded build info record from the binary.

Build inputs for both channels:

- `LAPCRAFT_CHANNEL`: `preview` or `stable`; selects app ID, title, data folder, API base, feed URL, package names and the embedded binary channel.
- `LAPCRAFT_BUILD_NUMBER`: unsigned integer shown as the build identity and in the macOS bundle version; packaging must pass the same value as the package build argument.
- `LAPCRAFT_UPDATE_PUBLIC_KEY`: base64 Ed25519 public key pinned in the build, decoded to 32 bytes by packaging. Updates are unavailable when it is empty.
- Update feed: `desktop-latest-<platform>.json` with `{"manifest":{...},"signature":"<base64>"}` signed over the manifest JSON. The manifest pins `channel`, `version`, `build`, `url`, `notes`, `sha256` and, for macOS app bundles, the signed `staged_sha256` digest. Feed and asset URLs must use HTTPS. macOS uses `desktop-latest-macos-aarch64.json`, Linux uses `desktop-latest-linux-x86_64.json`, and future Windows builds use `desktop-latest-windows-x86_64.json`.

The desktop workspace package version in `desktop/Cargo.toml` is the single version source for the binary, about screen and package scripts. CI extract that version and set `LAPCRAFT_BUILD_NUMBER` from the commit count before building.

CI builds signed preview DMGs and AppImages on push to `main` and on manual `Desktop` workflow dispatch from `main`, then publishes `LapCraft-Preview.dmg`, `LapCraft-Preview-x86_64.AppImage` and any signed update feeds to the rolling `preview-latest` release. Pull requests run the desktop checks and tests without packaging. The preview macOS job uses the `desktop` environment secrets `MACOS_CERTIFICATE_P12` and `MACOS_CERTIFICATE_PASSWORD`; both channels read optional repository variables `LAPCRAFT_UPDATE_PUBLIC_KEY`, or channel-specific `LAPCRAFT_UPDATE_PUBLIC_KEY_PREVIEW` and `LAPCRAFT_UPDATE_PUBLIC_KEY_STABLE`. Signed update feeds are generated with `LAPCRAFT_UPDATE_PRIVATE_KEY_PREVIEW` or `LAPCRAFT_UPDATE_PRIVATE_KEY_STABLE` secrets when the matching public key variable is set. Stable desktop releases are built by the manual `Release` workflow with product `desktop`, publish `LapCraft.dmg`, `LapCraft-x86_64.AppImage` and update feeds to `desktop-v<version>` and the rolling `desktop-stable` release, and require both the public key and matching private key.

### Windows

`desktop-check-windows` in `.github/workflows/desktop.yml` compiles the entire desktop workspace with `cargo check --workspace --all-targets` against MSYS2 FFmpeg on Windows. Windows has no package, installer or support claim yet.
