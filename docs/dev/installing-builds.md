# Installing a build on a phone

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