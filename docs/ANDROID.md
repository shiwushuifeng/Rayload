# Rayload for Android

Rayload is an independently branded Android port of Rayburst. It targets API
level 37 (Android 17) and supports API level 24 (Android 7) and later.

## Editions and release artifacts

The release workflow builds four ARM64 APK editions plus the Linux CLI:

| Edition | Artifact | Features / Notes |
| --- | --- | --- |
| Full (ARM64) | `Rayload-<version>-full-arm64.apk` | `--features plugin_engine`; includes LAN pairing, Web File Transfer, AI download (test) and JSON plugin engine |
| Lite (ARM64) | `Rayload-<version>-lite-arm64.apk` | Default Cargo features (`lite`); excludes LAN pairing, Web File Transfer and plugin engine |
| F-Droid flavor (ARM64) | `Rayload-<version>-fdroid-arm64.apk` | `RAYLOAD_FDROID=1` + `--features fdroid,plugin_engine`; separate package ID `com.shiwushuifeng.rayload.fdroid`, no GitHub self-updater |
| Demo (ARM64) | `Rayload-<version>-demo-arm64.apk` | `VITE_RAYLOAD_DEMO=1` + `--features plugin_engine`; bundled sample data |

The expanded matrix runs on the next `v*` tag. The current `v1.0.5` release
predates it and ships `Rayload-1.0.5-android-arm64-v8a.apk` and the Linux CLI.

## Install

1. Download the desired ARM64 APK from [GitHub Releases](https://github.com/shiwushuifeng/Rayload/releases/latest)
   (recommended: `Rayload-<version>-full-arm64.apk`).
2. On first launch, allow **All files access** so Rayload can write to the
   public `Download/Rayload` directory.
3. Allow notifications and battery optimization exemption when prompted.

The ARM64 package contains the Android build of `aria2-next` and does not
require a separate engine installation.

The debug package uses the Android debug certificate. Uninstall the other
package before switching between debug and release builds because their signing
identities differ.

## Browser extension

Use any Android browser extension that supports Aria2 JSON-RPC. Configure it
with `http://127.0.0.1:6800/jsonrpc` and copy the RPC secret from Rayload's
Advanced settings.

Standard Chrome for Android does not load desktop extensions. Use Firefox
Android or a Chromium fork that supports extension sideloading; the exact
install UI depends on the browser build.

## Build

```bash
pnpm install
pnpm android:prepare

# Lite (default): core downloader
pnpm tauri android build --apk --target aarch64

# Full: LAN pairing, Web File Transfer, AI download and plugin engine
pnpm tauri android build --apk --target aarch64 --features plugin_engine

# F-Droid flavor: full features and separate application ID
RAYLOAD_FDROID=1 pnpm tauri android build --apk --target aarch64 --features fdroid,plugin_engine

# Demo: bundled sample data
VITE_RAYLOAD_DEMO=1 pnpm tauri android build --apk --target aarch64 --features plugin_engine

# Debug build (append --debug to any variant above)
pnpm tauri android build --apk --target aarch64 --features plugin_engine --debug
```

The x86_64 Full build is not part of the CI release matrix yet because it
requires a locally built x86_64 Aria2 engine (not committed under
`src-tauri/binaries/`).

`scripts/configure-android.mjs` re-applies the API 37 manifest, deep links,
foreground service, release signing, and aria2 native-library packaging after
the generated project changes. Do not run `tauri android init` over the
committed Android project because it replaces the Rayload-specific native
integration. The ignored local release key is stored under `signing/`; retain
it to install future builds over this APK.

## Platform differences

- In-app desktop updates are not supported on Android; install newer APKs.
- The floating window, tray, desktop drag-out, and autostart-at-login features
  are desktop-only.
- Android uses a single WebView and opens the add-task form inside the main page.
- Magnet, ED2K, Thunder, and Rayload links are registered through Android
  intent filters.
- Deleted downloads are moved to the hidden `.trash` directory inside the
  configured download folder.
