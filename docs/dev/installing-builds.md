# Installing a build on a phone

Two packages exist, and they do not replace each other:

- `io.github.jlai403.lapcraft` (stable)
- `io.github.jlai403.lapcraft.preview` (preview)

Check which one is installed and which version:

```sh
adb shell dumpsys package io.github.jlai403.lapcraft.preview 2>/dev/null | grep -iE "versionCode|versionName" | head
adb shell dumpsys package io.github.jlai403.lapcraft 2>/dev/null | grep -iE "versionCode|versionName" | head
```

## Debug cannot install over a release build

`debug` shares `applicationId` with `stable` and is signed with the public debug key, so `adb install` fails with `INSTALL_FAILED_UPDATE_INCOMPATIBLE` on a phone that has the stable or preview release. Do not try to build a signed APK locally. The release key lives only in the GitHub `android` environment.

## Where a release APK comes from

- Preview: `https://github.com/jlai403/lapcraft/releases/download/preview-latest/LapCraft-preview.apk`
- Stable: `https://github.com/jlai403/lapcraft/releases/latest/download/LapCraft.apk`
- A per-build tag (for example `v0.2.393`) also carries `LapCraft-preview.apk`, so an Obtainium config pinned to a tag keeps resolving after promotion.

Preview is not built on PRs: the `android-preview` job is `skipping` there. Only pushes to `main` publish `preview-latest`.

## "I do not see the change I expected"

1. Confirm the installed `versionCode` moved. If it did not, you are looking at a stale install.
2. Uninstall and reinstall. Export the library first, since uninstalling clears `filesDir`.
3. Check that you installed the package you think you did. The preview label and icon differ from stable; both can be installed side by side.
4. Obtainium configs pinned to a per-build tag keep resolving after promotion, but only the `releases/latest/download/LapCraft.apk` link tracks the stable release.