<div align="center">

<img src="docs/screenshots/logo.png" width="112" alt="Rayload logo" />

# Rayload

> 🚀 致力于打造 Android 平台最纯粹、极速、可定制的开源下载器。无广告，无遥测，由极客打造，为极客服务。
>
> 🚀 Building the purest, fastest and most customizable open-source downloader
> for Android. No ads, no telemetry — built by geeks, for geeks.

**A fast, private Android downloader for HTTP, BitTorrent, Magnet and ED2K.**

Built on Aria2 Next with a mobile-first interface, background downloads,
share-to-download, a floating speed dashboard and a keep-awake mode.

[<img src="https://img.shields.io/github/v/release/shiwushuifeng/Rayload?style=flat-square&label=release" alt="Latest release" />](https://github.com/shiwushuifeng/Rayload/releases/latest)
[<img src="https://github.com/shiwushuifeng/Rayload/actions/workflows/release.yml/badge.svg" alt="Release workflow" />](https://github.com/shiwushuifeng/Rayload/actions/workflows/release.yml)
<img src="https://img.shields.io/badge/Android-7.0%2B-3DDC84?style=flat-square&logo=android&logoColor=white" alt="Android 7.0+" />
<img src="https://img.shields.io/badge/ABI-arm64--v8a-4C8BF5?style=flat-square" alt="arm64-v8a" />
<img src="https://img.shields.io/badge/License-GPLv3-2EA44F?style=flat-square" alt="GPL-3.0 License" />
<img src="https://img.shields.io/badge/F--Droid-coming%20soon-1976D2?style=flat-square&logo=f-droid&logoColor=white" alt="F-Droid (coming soon)" />
<img src="https://img.shields.io/github/stars/shiwushuifeng/Rayload?style=flat-square" alt="GitHub stars" />

[**Download APK**](https://github.com/shiwushuifeng/Rayload/releases/latest) ·
[Why Rayload](#why-rayload) · [Screenshots](#screenshots) · [Roadmap](ROADMAP.md) ·
[Build](#build-from-source) · [简体中文](#简体中文)

</div>

<!-- language-selector:start -->
<details>
<summary>🌐 Language / 语言 / 語言 / Язык</summary>

[**English + 简体中文**](README.md) · [简体中文 · Chinese Simplified](docs/README.zh-CN.md) · [繁體中文 · Chinese Traditional](docs/README.zh-TW.md) · [日本語 · Japanese](docs/README.ja.md) · [한국어 · Korean](docs/README.ko.md) · [Français · French](docs/README.fr.md) · [Deutsch · German](docs/README.de.md) · [Español · Spanish](docs/README.es.md) · [Português · Portuguese (Brazil)](docs/README.pt-BR.md) · [Русский · Russian](docs/README.ru.md) · [Türkçe · Turkish](docs/README.tr.md) · [العربية · Arabic](docs/README.ar.md) · [Български · Bulgarian](docs/README.bg.md) · [Català · Catalan](docs/README.ca.md) · [Ελληνικά · Greek](docs/README.el.md) · [فارسی · Persian](docs/README.fa.md) · [Magyar · Hungarian](docs/README.hu.md) · [हिन्दी · Hindi](docs/README.hi.md) · [Bahasa Indonesia · Indonesian](docs/README.id.md) · [Italiano · Italian](docs/README.it.md) · [Norsk Bokmål · Norwegian](docs/README.nb.md) · [Nederlands · Dutch](docs/README.nl.md) · [Polski · Polish](docs/README.pl.md) · [Română · Romanian](docs/README.ro.md) · [ไทย · Thai](docs/README.th.md) · [Українська · Ukrainian](docs/README.uk.md) · [Tiếng Việt · Vietnamese](docs/README.vi.md)

</details>
<!-- language-selector:end -->

## 📚 Documentation

New to Rayload? Start with the quick start, then open the guide for your setup.

| Guide | What you will find |
| --- | --- |
| ⬇️ [Download Guide](./docs/DOWNLOAD.md) | Pick the right APK for your device, verify the checksum and install the CLI. |
| 🚀 [Quick Start](./docs/QUICK_START.md) | Install the right APK, grant permissions and run your first download. |
| 🌐 [LAN Networking](./docs/LAN_GUIDE.md) | Mutual pairing, QR and LAN discovery, cross-device tasks and live statistics. |
| 🔌 [Plugin Development](./docs/PLUGIN_DEVELOPMENT_GUIDE.md) | JSON parsing rules, network whitelists, header rewrites and the `{{password}}` variable. |
| 💻 [CLI Manual](./docs/HEADLESS_CLI.md) | Headless NAS/server deployment, YAML configuration and the full `ray` command set. |
| ❓ [FAQ](./docs/FAQ.md) | Slow downloads, pairing failures, denied permissions and link parsing errors. |
| 📱 [Android Notes](./docs/ANDROID.md) | Build variants, signing identities and Android-specific behavior. |
| 🗺️ [Roadmap](ROADMAP.md) | Planned features and engineering direction. |

## ⚠️ Disclaimer (免责声明)

> **English:** Rayload is a purely technical download tool. It does not provide,
> host, or distribute any copyrighted content. Users are solely responsible for
> ensuring their downloads comply with local laws and copyright regulations.
>
> **AI features (test):** AI-assisted search and download features are
> experimental and may change or be removed without notice. AI model output and
> third-party resource sources can be inaccurate, incomplete, outdated, or
> unsuitable. You must independently verify any result before downloading,
> installing, or using it. You are solely responsible for how you use AI
> features, for the content you download, and for complying with applicable laws
> and the terms of any model provider, resource source, or third-party rights.
> Rayload and its maintainers provide these features "as is", do not control or
> endorse AI output or third-party content, and accept no legal liability
> arising from their use.
>
> **中文：** 本项目仅供技术交流与学习，请勿用于任何商业用途或非法下载。
> Rayload 仅提供 P2P/HTTP 下载技术，不存储、不提供、不分发任何下载资源内容；
> 用户应确保所下载内容拥有合法版权，并自行承担相关法律责任。
>
> **AI 功能（测试）：** AI 辅助搜索与下载功能仍处于测试阶段，可能随时调整或
> 移除。模型输出及第三方资源源的检索结果可能不准确、不完整、已过时或不适用；
> 下载、安装或使用前请自行核实。使用 AI 功能、下载内容以及遵守适用法律、
> 模型服务条款、资源源条款和第三方权利的责任均由用户自行承担。Rayload 及其
> 维护者不对 AI 生成结果或第三方内容提供保证，亦不承担因使用上述功能产生的
> 任何法律责任。

## Screenshots

<table>
  <tr>
    <td align="center"><img src="docs/screenshots/task-list.webp" width="270" alt="Rayload task list" /><br /><sub>Seamless task list with progress and quick actions</sub></td>
    <td align="center"><img src="docs/screenshots/speedometer.webp" width="270" alt="Rayload speedometer panel" /><br /><sub>Floating live dashboard, limits and bulk controls</sub></td>
  </tr>
  <tr>
    <td align="center"><img src="docs/screenshots/keep-awake.webp" width="270" alt="Rayload keep-awake mode" /><br /><sub>Keep-awake dashboard with live speed and task count</sub></td>
    <td align="center"><img src="docs/screenshots/settings.webp" width="270" alt="Rayload settings" /><br /><sub>Android-first settings and 27 interface languages</sub></td>
  </tr>
</table>

## Why Rayload

- **One downloader for every link.** HTTP/HTTPS, FTP, BitTorrent, magnet links,
  Metalink and ED2K run through the same Aria2 Next engine.
- **Designed for phones, not ported from desktop.** Share links from any
  browser, download in the background, and control everything from a floating
  speedometer or the foreground notification.
- **Private by design.** No account, no telemetry and no cloud relay. The local
  Aria2 JSON-RPC endpoint is authenticated and bound to the device.
- **Made to fit your workflow.** Infinite task list, full/compact cards, speed
  limits, scheduled limits, file selection, task trash, themes and a
  customizable bottom navigation.

## Vision

Rayload aims to be the most focused, fastest and most customizable open-source
downloader on Android. We are building a downloader that stays private by
default, runs every protocol through one reliable engine, feels native on a
phone, and grows through themes and plugins without losing its simplicity. See
the [roadmap](ROADMAP.md) for what comes next.

## v1.0.5 Highlights

> Stable release. AI-assisted search and download is experimental and remains
> subject to change or removal; review the disclaimer above before enabling it.

- **LAN connection wizard**: pair devices with a code or QR flow, check
  fingerprints, then push tasks and view live statistics from paired devices.
- **Web File Transfer**: open a browser on the phone or a computer on the same
  network and transfer files in both directions through a pairing code and a
  session cookie. The Web Transfer entry can be disabled in navigation settings.
- **AI download (test)**: describe a request, pick a candidate from the
  configured resource sources, and confirm before downloading. Download URLs
  come only from source results, never from model output. OpenAI-compatible,
  Anthropic, Azure OpenAI and Alibaba Cloud DashScope providers are supported,
  and API keys are protected by Android Keystore + AES-GCM.
- **First-download orb guide**: the floating speed orb can offer a one-time
  enable guide after the first download; it is off by default.
- **Smaller IPC payloads**: task snapshots now send incremental updates and a
  compact task-row projection instead of the full task list on every tick.
- **UI and reliability fixes**: 44px minimum touch targets, the AI settings
  checkbox layout, the About panel, Android `content://` handling for Web
  transfer and opening the download folder from Web transfer.

## Features

### Downloads

- Multi-protocol engine: HTTP, HTTPS, FTP, BitTorrent, magnet, Metalink and ED2K.
- Pause, resume, retry and remove individual tasks; bulk pause and resume.
- Per-task speed limits plus scheduled global limits.
- BitTorrent file selection with select-all, independent scrolling and
  configurable download policy.
- Tracker management, peer blocklists, DHT, PEX, LPD and encrypted transport.
- SHA-256 verification and a recoverable file trash for downloaded files.

### AI-assisted search (test)

- Describe a download in natural language, inspect candidates from the
  configured resource sources, and confirm before adding a task.
- Manage multiple sources, including a GitHub Releases preset, and use
  OpenAI-compatible, Anthropic, Azure OpenAI or Alibaba Cloud DashScope
  providers. API keys are protected by Android Keystore + AES-GCM.
- AI-assisted search is experimental and may change or be removed; see the
  disclaimer above.

### Mobile experience

- Seamless infinite-scroll task list with full and compact display modes.
- Floating speedometer with live speeds, connection quality, task counts, bulk
  controls, limits and engine restart.
- Edge-docked speed chip that can be dragged back into the full capsule.
- Keep-awake dashboard with theme-aware logo, breathing glow, live speed and
  active task count; respects reduced-motion settings.
- Share-to-download from browsers and other apps, with files saved to the public
  `Download/Rayload` folder by default.
- LAN connection wizard with code/QR pairing, remote task push and live
  paired-device statistics.
- Web File Transfer on port 6767: a browser on the same network can upload and
  download files after pairing with a code and session cookie; the navigation
  entry can be hidden.

### Android integration

- Foreground download service with a localized persistent notification and
  working pause/resume actions.
- Native wake lock while downloading, optional screen-on keep-awake mode, and
  optional shutdown when all downloads finish.
- DocumentsUI folder picker, FileProvider sharing, all-files access guidance and
  battery-optimization guidance.
- Static gold launcher icon plus in-app theme palettes: gold, violet, blue and
  teal.

### Customization

- Light, dark and system appearance; keep-awake mode adds a quick light/dark
  toggle.
- Choose the app logo, launcher icon, card density and navigation entries.
- 27 interface languages with English as the schema fallback.

### Extensibility and headless

- Declarative JSON rule plugins parse share links, POST extraction codes and
  resolve CDN URLs without executing arbitrary code.
- Every capability is declared, risk-graded and explicitly granted by the user;
  the Rust host re-checks the grant intersection and host allow-list per request.
- Script plugins remain available for advanced cases, behind a high-risk warning.
- The `ray` CLI provides the same LAN API and Aria2 engine on Linux servers.

## Editions

GitHub Releases publishes the ARM64 editions below; asset names include the
release version. The expanded matrix is built by the release workflow on the
next `v*` tag. The current `v1.0.5` release predates it and provides the Full
ARM64 APK (`Rayload-1.0.5-android-arm64-v8a.apk`) and the Linux CLI.

| Edition | Artifact | Best for |
| --- | --- | --- |
| Full (ARM64) — **recommended** | `Rayload-<version>-full-arm64.apk` | Almost every modern phone and tablet: mutual LAN pairing, Web File Transfer, AI download and the JSON plugin engine. |
| Lite (ARM64) | `Rayload-<version>-lite-arm64.apk` | Core downloader without LAN pairing, Web File Transfer or plugin engine; smallest install. |
| F-Droid flavor (ARM64) | `Rayload-<version>-fdroid-arm64.apk` | Separate application ID so it installs next to the main build; no GitHub updater. Official F-Droid listing is still pending. |
| Demo (ARM64) | `Rayload-<version>-demo-arm64.apk` | Bundled sample data for screenshots and demos. |
| CLI (Linux x86_64) | `rayload-cli-v<version>-linux-x86_64.tar.gz` | NAS, home servers and headless Linux boxes managed over SSH. |

The **Full ARM64** build is recommended for most users. The x86_64 Full build is
supported for emulators and x86_64 tablets, but it requires a local x86_64 Aria2
engine and is not part of the CI release set yet. The step-by-step chooser,
checksum verification and CLI install live in
[docs/DOWNLOAD.md](./docs/DOWNLOAD.md).

## Installation

Download the latest ARM64 APK from
[GitHub Releases](https://github.com/shiwushuifeng/Rayload/releases/latest):

| Item           | Requirement                 |
| -------------- | --------------------------- |
| Minimum system | Android 7.0 / API 24        |
| Target system  | Android 17 / API 37         |
| Production ABIs | `arm64-v8a`, `x86_64`      |
| Application ID | `com.shiwushuifeng.rayload` |

Release artifacts:

| Artifact | Purpose |
| --- | --- |
| `Rayload-<version>-full-arm64.apk` | Full ARM64 build with LAN, Web File Transfer, AI download and plugin engine |
| `Rayload-<version>-lite-arm64.apk` | Lite ARM64 build (core downloader) |
| `Rayload-<version>-fdroid-arm64.apk` | F-Droid flavor ARM64 build (separate application ID) |
| `Rayload-<version>-demo-arm64.apk` | Demo ARM64 build with bundled sample data |
| `rayload-cli-v<version>-linux-x86_64.tar.gz` | Linux headless CLI (`ray`, `rayload` and YAML example) |
| `SHA256SUMS-v<version>.txt` | SHA-256 checksums for all release artifacts |

The expanded release matrix is described under
[Continuous integration](#continuous-integration). The current `v1.0.5`
release contains the Full ARM64 APK
(`Rayload-1.0.5-android-arm64-v8a.apk`), its checksum and the Linux CLI
archive.

### Quick start

1. Download the latest APK from Releases and install it on an ARM64 device.
2. Grant all-files access and allow notifications so downloads can run in the
   background.
3. Tap **+** or share a link from any browser to start your first download.

For reliable long downloads, also allow battery-optimization exemption. The
default download folder is `/storage/emulated/0/Download/Rayload`.

Release APKs use the independent Rayload signing identity. Debug APKs use the
Android debug certificate; uninstall the other variant before switching between
them. Rayload does not target desktop platforms. Standard Chrome for Android
cannot load desktop extensions; use Firefox for Android or a Chromium build with
extension sideloading for browser integration.

## Browser RPC configuration

Rayload exposes an authenticated Aria2 JSON-RPC endpoint on the device:

```text
Address: http://127.0.0.1:6800/jsonrpc
Secret:  Settings → Advanced → RPC Secret
```

Install an extension compatible with Aria2 JSON-RPC in Firefox for Android or a
Chromium build that supports extension sideloading, then enter the address and
paste the RPC secret.

## Build from source

### Dependencies

| Tool        | Version or target                   |
| ----------- | ----------------------------------- |
| Node.js     | 22 or newer                         |
| pnpm        | `11.5.2`, matching `packageManager` |
| Rust        | stable with `aarch64-linux-android` |
| Java        | JDK 21                              |
| Android SDK | Platform 37 and Build Tools 37.0.0  |
| Android NDK | `29.0.14206865`                     |
| Git         | current stable                      |

```bash
rustup target add aarch64-linux-android

export JAVA_HOME=/path/to/jdk-21
export ANDROID_HOME=/path/to/android-sdk
export ANDROID_SDK_ROOT="$ANDROID_HOME"
export NDK_HOME="$ANDROID_HOME/ndk/29.0.14206865"

pnpm install
pnpm android:prepare

# Lite (default): core downloader
pnpm tauri android build --apk --target aarch64

# Full: LAN pairing, Web File Transfer, AI download and the plugin engine
pnpm tauri android build --apk --target aarch64 --features plugin_engine

# F-Droid flavor: full features and a separate application ID
RAYLOAD_FDROID=1 pnpm tauri android build --apk --target aarch64 --features fdroid,plugin_engine

# Demo: bundled sample data
VITE_RAYLOAD_DEMO=1 pnpm tauri android build --apk --target aarch64 --features plugin_engine
```

Build a debug APK with `--debug`. Release signing is read from the local
`signing/keystore.properties` file; keystores and passwords are never committed.
The F-Droid flavor is signed with the Rayload release key here; it uses a
separate application ID and does not include the GitHub self-updater.

### Headless CLI

The desktop/Linux build also ships `ray`, a terminal download console with
YAML config, daemon mode, task control and the LAN API. `rayload` and
`rayload-cli` remain compatibility names. See
[docs/HEADLESS_CLI.md](docs/HEADLESS_CLI.md) for the full command reference,
security check, environment variables and the non-root Docker image:

```bash
curl -fsSL https://raw.githubusercontent.com/shiwushuifeng/Rayload/main/scripts/install-cli.sh | sh
```

This installs `ray` and `rayload` into `~/.local/bin` without `sudo`. The
installer asks whether to install for the current user (default) or
system-wide, offers first-time `ray init`, and can enable start on boot. To
build from source instead:

```bash
cargo build --release --manifest-path src-tauri/Cargo.toml --features cli --bin ray
./src-tauri/target/release/ray security-check
```

The customized Android Studio project lives in `src-tauri/gen/android` and must
be preserved. Do not run `tauri android init` over it; that would replace
Rayload's share target, foreground service, DocumentsUI bridge and Kotlin entry
point.

### Quality checks

```bash
pnpm lint
pnpm format:check
pnpm check:repo
pnpm test
npx vue-tsc --noEmit
cargo test --manifest-path src-tauri/Cargo.toml --workspace --all-targets
```

## Continuous integration

The [Release workflow](./.github/workflows/release.yml) runs on every `v*` tag
and can be started manually from the Actions tab. It builds four ARM64 APK
editions (Full, Lite, F-Droid flavor and Demo) plus the Linux x86_64 CLI in
parallel, signs the APKs with the repository signing secrets, generates
per-file SHA-256 checksums, and publishes one GitHub Release with an aggregate
`SHA256SUMS-v<version>.txt` file. Manual runs and runs without signing secrets
only produce workflow artifacts and never publish a release.

Signed releases require the `ANDROID_KEYSTORE_BASE64`, `ANDROID_KEY_ALIAS` and
`ANDROID_KEYSTORE_PASSWORD` repository secrets. The x86_64 Full build is not
part of this workflow yet because its Aria2 engine must be built separately.

## Project structure

### Architecture

```text
Vue 3 + Pinia + Naive UI
          │ Tauri IPC
Rust backend + native Android bridge
          │ JSON-RPC / process control
      Aria2 Next (arm64-v8a)
```

```text
src/                         Vue frontend
src-tauri/src/               Rust backend and native services
src-tauri/gen/android/       Customized Android Studio project
src-tauri/locales/           Native JSON translations
src/shared/locales/          Frontend JSON translations
scripts/android/             Android Kotlin source templates
.github/workflows/           Release and CI workflow
docs/screenshots/            README screenshots
ROADMAP.md                   Product and engineering roadmap
```

## Troubleshooting and FAQ

### The notification has no pause or resume button

Allow notifications for Rayload, disable battery optimization, and reopen the
app once. Some customized Android ROMs also hide notification actions until the
foreground service is restarted.

### Downloads stop in the background

Exclude Rayload from battery and deep-sleep restrictions. Keeping the app open,
or using keep-awake mode while charging, helps on aggressive vendor ROMs.

### My browser cannot connect to the RPC endpoint

Chrome for Android cannot load desktop extensions. Use Firefox for Android or a
Chromium build that supports extension sideloading, then enter the address and
RPC secret from **Settings → Advanced**.

### "App not installed" appears when switching builds

Release and debug APKs use different signing identities. Uninstall the existing
version before installing the other variant.

More answers are in the [full FAQ](docs/FAQ.md).

## Contributing and support

- Found a bug or have a feature request? Open an issue with the app version,
  device model and reproduction steps.
- Pull requests are welcome for Android behavior, translations and documentation.
- If Rayload saves you time, a star helps other Android users find it.

## License and attribution

Rayload is licensed under the **GNU General Public License v3.0 only
(GPL-3.0)**. It is an independent, unofficial Android port based on
[Rayburst](https://github.com/AnInsomniacy/rayburst), created by
**AnInsomniacy** and licensed under the MIT License. The bundled Aria2 Next
(`aria2-next`) engine is licensed under **GPL-2.0-or-later**.

| Component | License |
| --------- | ------- |
| Rayload | GPL-3.0-only |
| Rayburst | MIT |
| aria2-next | GPL-2.0-or-later |

Copyright and license notices for all third-party components, including the
preserved Rayburst MIT text, are documented in [NOTICE](NOTICE). Rayload is
independently maintained and is not an official Rayburst release or endorsed by
the original author.

## Support

❤️ 喜欢这个项目？欢迎 [赞助与支持 (Sponsor)](./SPONSOR.md)

---

## 简体中文

<div align="center">

**极速、私密的 Android 下载器：HTTP、BitTorrent、Magnet、ED2K 一个应用全搞定。**

[**下载 APK**](https://github.com/shiwushuifeng/Rayload/releases/latest) ·
[功能](#功能亮点) · [截图](#截图) · [路线图](ROADMAP.md) · [编译](#从源码编译)

</div>

Rayload 是 Rayburst 的独立非官方 Android 移植版，仅专注于 Android 平台。
项目使用 Tauri、Rust、Vue 3 和 Aria2 Next 构建，提供移动端界面、系统分享、
后台下载、通知、公共下载目录集成以及本地 Aria2 JSON-RPC 服务。

### 📚 文档导航 (Documentation)

第一次使用 Rayload？先看快速上手，再按使用场景打开对应指南。

| 文档 | 内容简介 |
| --- | --- |
| 🚀 [快速上手](./docs/QUICK_START.md) | 选择正确的安装包、授予权限并完成第一个下载。 |
| 🌐 [局域网互联指南](./docs/LAN_GUIDE.md) | 双向配对、扫码与局域网发现、跨端任务推送与实时统计。 |
| 🔌 [插件开发指南](./docs/PLUGIN_DEVELOPMENT_GUIDE.md) | JSON 解析规则、网络白名单、请求头改写与 `{{password}}` 变量。 |
| 💻 [CLI 命令行手册](./docs/HEADLESS_CLI.md) | NAS/服务器无头部署、YAML 配置详解与 `ray` 命令全集。 |
| ❓ [常见问题](./docs/FAQ.md) | 下载慢、配对失败、权限被拒与链接解析失败。 |
| 📱 [Android 说明](./docs/ANDROID.md) | 构建变体、签名差异与 Android 平台特性。 |
| 🗺️ [路线图](ROADMAP.md) | 计划中的功能与工程方向。 |

### 项目愿景

打造 Android 平台上最纯粹、极速、可定制的开源下载器。坚持隐私优先，用一个
引擎处理所有协议，提供原生移动端体验，并通过主题与插件持续扩展。未来计划见
[路线图](ROADMAP.md)。

### v1.0.5 更新亮点

> 稳定版。AI 辅助搜索与下载属于测试功能，可能随时调整或移除；启用前请阅读上方免责声明。

- **局域网连接向导**：通过配对码或扫码发现并连接设备，核对指纹后推送任务、
  查看已配对设备的实时统计。
- **Web 文件互传**：同一局域网内的手机或电脑浏览器可通过配对码与会话 Cookie
  双向传输文件；导航栏中的“Web 互传”入口可以关闭。
- **AI 下载（测试）**：描述需求后从已配置资源源中选择候选项，确认后再下载。
  下载地址只来自资源源结果，不直接使用模型输出。支持 OpenAI 兼容接口、
  Anthropic、Azure OpenAI 与阿里云 DashScope，API 密钥使用 Android Keystore +
  AES-GCM 保护。
- **首次下载悬浮球引导**：首次下载完成后可一次性提示开启悬浮速度球，默认关闭。
- **更轻的 IPC 负载**：任务快照改为增量更新与精简任务行投影，不再每次全量发送
  任务列表。
- **界面与稳定性修复**：44px 最小触控目标、AI 设置复选框布局、关于面板、
  Web 互传的 Android `content://` 文件处理，以及从 Web 互传打开下载目录。

### 截图

<table>
  <tr>
    <td align="center"><img src="docs/screenshots/task-list.webp" width="270" alt="任务列表" /><br /><sub>无缝任务列表与快捷操作</sub></td>
    <td align="center"><img src="docs/screenshots/speedometer.webp" width="270" alt="速度球面板" /><br /><sub>悬浮实时状态、限速与批量控制</sub></td>
  </tr>
  <tr>
    <td align="center"><img src="docs/screenshots/keep-awake.webp" width="270" alt="不息屏挂机" /><br /><sub>挂机页：实时速度与任务数</sub></td>
    <td align="center"><img src="docs/screenshots/settings.webp" width="270" alt="设置" /><br /><sub>Android 优先的设置与 27 种语言</sub></td>
  </tr>
</table>

### 功能亮点

- **一个引擎下载所有链接**：HTTP/HTTPS、FTP、BitTorrent、磁力链、Metalink、ED2K。
- **为手机而生**：浏览器分享即下载、后台前台服务、通知栏暂停/继续、悬浮速度球与不息屏挂机。
- **隐私优先**：无账号、无遥测、无云端中转；本地 Aria2 JSON-RPC 带鉴权并仅绑定本机。
- **AI 下载（测试）**：描述需求后从已配置资源源中挑选候选并确认下载，下载地址只来自资源源结果，不直接使用模型输出；支持 OpenAI 兼容接口、Anthropic、Azure OpenAI 与阿里云 DashScope，API 密钥通过 Android Keystore + AES-GCM 保护。
- **多端互联**：双向配对、指纹核对、跨端推任务与全部设备实时统计，以及同一局域网内通过配对码和会话 Cookie 与浏览器互传文件。
- **可扩展**：JSON 插件规则、分级权限授权、域名白名单，以及面向服务器的 `ray` CLI。
- **顺手好用**：无限滚动任务列表、完整/紧凑卡片、限速与定时限速、种子文件全选、回收站、主题与底部导航自定义。

### 发行版选择

GitHub Releases 发布以下 ARM64 版本，产物名称包含版本号。扩展后的构建矩阵会在下一个
`v*` 标签由发布工作流构建；当前 `v1.0.5` 正式版早于该矩阵，仅提供完整版 ARM64 APK
（`Rayload-1.0.5-android-arm64-v8a.apk`）与 Linux CLI。

| 发行版 | 产物 | 适用人群 |
| --- | --- | --- |
| 完整版（ARM64） | `Rayload-<version>-full-arm64.apk` | 需要双向局域网配对、Web 文件互传、AI 下载与 JSON 插件引擎的用户；推荐大多数用户选择。 |
| 轻量版（ARM64） | `Rayload-<version>-lite-arm64.apk` | 只需要核心下载功能、希望安装包更小的手机与平板。 |
| F-Droid 版本（ARM64） | `Rayload-<version>-fdroid-arm64.apk` | 使用独立包名，可与主版本同时安装；不含 GitHub 自更新。官方 F-Droid 仓库收录仍在等待中。 |
| 演示版（ARM64） | `Rayload-<version>-demo-arm64.apk` | 内置示例数据，用于截图与演示。 |
| CLI 版（Linux x86_64） | `rayload-cli-v<version>-linux-x86_64.tar.gz` | NAS、家庭服务器与通过 SSH 管理的无头 Linux 主机。 |

**完整版（ARM64）** 推荐大多数用户使用。x86_64 完整版仍支持模拟器和 x86_64 平板，
但需要本地自行构建 x86_64 Aria2 引擎，目前暂未纳入 CI 发布矩阵。

### 安装

从 [GitHub Releases](https://github.com/shiwushuifeng/Rayload/releases/latest)
下载最新 ARM64 APK：

| 项目     | 要求                        |
| -------- | --------------------------- |
| 最低系统 | Android 7.0 / API 24        |
| 目标系统 | Android 17 / API 37         |
| 生产架构 | `arm64-v8a`、`x86_64`       |
| 应用包名 | `com.shiwushuifeng.rayload` |

发布附件：

| 附件 | 用途 |
| --- | --- |
| `Rayload-<version>-full-arm64.apk` | 含局域网、Web 文件互传、AI 下载与插件引擎的 ARM64 完整包 |
| `Rayload-<version>-lite-arm64.apk` | ARM64 轻量包（核心下载功能） |
| `Rayload-<version>-fdroid-arm64.apk` | F-Droid 版本 ARM64 包（独立包名） |
| `Rayload-<version>-demo-arm64.apk` | 内置示例数据的 ARM64 演示包 |
| `rayload-cli-v<version>-linux-x86_64.tar.gz` | Linux 无界面 CLI（含 `ray`、`rayload` 与 YAML 示例） |
| `SHA256SUMS-v<version>.txt` | 全部发行产物的 SHA-256 校验值 |

完整发布矩阵见[持续集成](#持续集成)。当前 `v1.0.5` 正式版包含完整版 ARM64 APK
（`Rayload-1.0.5-android-arm64-v8a.apk`）、其校验文件与 Linux CLI 压缩包。

#### 快速开始

1. 从 Releases 下载最新 APK，并安装到 ARM64 设备。
2. 授予“所有文件访问权限”并允许通知，以便后台下载正常运行。
3. 点击 **+**，或从任意浏览器分享链接，开始第一个下载任务。

长时间下载建议同时授予电池优化豁免。默认下载目录为
`/storage/emulated/0/Download/Rayload`。

Release APK 使用 Rayload 独立签名，Debug APK 使用 Android 调试证书；两者签名
不同，切换安装前需要先卸载另一版本。

### 浏览器 RPC 配置

```text
地址：http://127.0.0.1:6800/jsonrpc
密钥：设置 → 高级 → RPC Secret
```

在 Firefox Android 或支持扩展侧载的 Chromium 浏览器中，安装兼容 Aria2
JSON-RPC 的扩展，填写上述地址，并粘贴设置页中的 RPC Secret。

### 从源码编译

```bash
rustup target add aarch64-linux-android

export JAVA_HOME=/path/to/jdk-21
export ANDROID_HOME=/path/to/android-sdk
export ANDROID_SDK_ROOT="$ANDROID_HOME"
export NDK_HOME="$ANDROID_HOME/ndk/29.0.14206865"

pnpm install
pnpm android:prepare

# 轻量版（默认）：核心下载功能
pnpm tauri android build --apk --target aarch64

# 完整版：局域网配对、Web 文件互传、AI 下载与插件引擎
pnpm tauri android build --apk --target aarch64 --features plugin_engine

# F-Droid 版本：完整功能与独立应用包名
RAYLOAD_FDROID=1 pnpm tauri android build --apk --target aarch64 --features fdroid,plugin_engine

# 演示版：内置示例数据
VITE_RAYLOAD_DEMO=1 pnpm tauri android build --apk --target aarch64 --features plugin_engine
```

调试包追加 `--debug`。Release 签名从本地 `signing/keystore.properties` 读取，
密钥库和密码不会提交到 Git。定制的 Android Studio 工程位于
`src-tauri/gen/android`，不要重新执行 `tauri android init`。
这里的 F-Droid 版本使用 Rayload 发布密钥签名，使用独立应用包名，不包含 GitHub
自更新。

### 质量检查

```bash
pnpm lint
pnpm format:check
pnpm check:repo
pnpm test
npx vue-tsc --noEmit
cargo test --manifest-path src-tauri/Cargo.toml --workspace --all-targets
```

### 持续集成

[Release 工作流](./.github/workflows/release.yml) 在推送 `v*` 标签时运行，也可在
Actions 页面手动触发。它会并行构建四个 ARM64 APK 版本（完整版、轻量版、F-Droid
版本与演示版）以及 Linux x86_64 CLI，使用仓库中的签名密钥签署 APK、生成每个文件
的 SHA-256 校验值，并在签名配置齐全时发布 GitHub Release 与汇总的
`SHA256SUMS-v<版本>.txt`。手动运行或缺少签名密钥时只生成工作流附件，不会发布
Release。

签名发布需要配置 `ANDROID_KEYSTORE_BASE64`、`ANDROID_KEY_ALIAS` 和
`ANDROID_KEYSTORE_PASSWORD` 三个仓库 Secret。x86_64 完整版暂未纳入该工作流，
因为它的 Aria2 引擎需要单独构建。

### 项目结构

```text
Vue 3 + Pinia + Naive UI
          │ Tauri IPC
Rust 后端 + Android 原生桥接
          │ JSON-RPC / 进程控制
      Aria2 Next (arm64-v8a)
```

```text
src/                         Vue 前端
src-tauri/src/               Rust 后端与原生服务
src-tauri/gen/android/       定制 Android Studio 工程
src-tauri/locales/           原生 JSON 翻译
src/shared/locales/          前端 JSON 翻译
scripts/android/             Android Kotlin 源模板
.github/workflows/           发布与 CI 工作流
docs/screenshots/            README 截图
ROADMAP.md                   产品与工程路线图
```

### 常见问题

#### 通知栏没有暂停/继续按钮

请允许 Rayload 发送通知、关闭电池优化，并重新打开一次应用。部分定制
Android 系统还会在前台服务重启前隐藏通知操作按钮。

#### 后台下载会中断

请将 Rayload 排除在电池优化和深度睡眠限制之外。在限制较激进的部分系统上，
保持应用打开或充电时使用不息屏模式会更稳定。

#### 浏览器无法连接 RPC

Chrome for Android 不支持桌面扩展。请使用 Firefox Android 或支持扩展侧载的
Chromium 构建，并填写**设置 → 高级**中的地址与 RPC Secret。

#### 切换安装包时提示“应用未安装”

Release 与 Debug APK 使用不同的签名证书。安装另一个版本前，请先卸载当前版本。

更多问题与排查步骤见 [完整常见问题](docs/FAQ.md)。

### 参与与支持

- 遇到问题请提交 Issue，并附上版本号、设备型号与复现步骤。
- 欢迎提交 Android 行为、翻译与文档相关的 Pull Request。
- 如果 Rayload 对你有帮助，点一个 Star 能让更多 Android 用户发现它。

### 致谢与许可

Rayload 以 **GNU General Public License v3.0（GPL-3.0）** 分发，是
**AnInsomniacy** 创建的 [Rayburst](https://github.com/AnInsomniacy/rayburst)
（MIT 许可）的独立非官方 Android 移植版。内置的 Aria2 Next（`aria2-next`）
引擎按 **GPL-2.0-or-later** 许可分发。

| 组件 | 许可证 |
| ---- | ------ |
| Rayload | GPL-3.0-only |
| Rayburst | MIT |
| aria2-next | GPL-2.0-or-later |

三方组件的版权与许可证声明（包括保留的 Rayburst MIT 全文）见
[NOTICE](./NOTICE)。Rayload 由独立维护者发布，不是 Rayburst 官方版本，也不代表
原作者背书。

### 支持

❤️ 喜欢这个项目？欢迎 [赞助与支持 (Sponsor)](./SPONSOR.md)

---

## Star History

[![Star History Chart](https://api.star-history.com/svg?repos=shiwushuifeng/Rayload&type=Date)](https://star-history.com/#shiwushuifeng/Rayload&Date)

<div align="center">

**⭐ If Rayload saves you time, give it a star — it helps more Android users find it.**

**⭐ 如果 Rayload 对你有帮助，请点一个 Star，让更多 Android 用户发现它。**

👉 [View the full roadmap](./ROADMAP.md) · [查看我们的完整开发路线图与未来目标 (Roadmap)](./ROADMAP.md)

</div>
