# 下载与安装指南

面向普通用户的选包说明。每个包都来自同一个代码库，区别只在功能集与目标设备。

## 快速选择

> 扩展后的 4 变体 ARM64 矩阵会在下一个 `v*` 标签由发布工作流构建；当前已发布的
> `v1.0.5` 正式版早于该矩阵，提供完整版 ARM64 APK
> （`Rayload-1.0.5-android-arm64-v8a.apk`）与 Linux CLI。

| 你的设备 | 推荐下载 | 说明 |
| --- | --- | --- |
| **绝大多数安卓手机 / 平板** | `Rayload-<version>-full-arm64.apk` | 完整功能：局域网互联、Web 文件互传、AI 下载（测试）与 JSON 插件引擎 |
| 只想要核心下载、不需要局域网/插件 | `Rayload-<version>-lite-arm64.apk` | 去掉局域网、Web 文件互传与插件引擎（保留核心下载与 AI 下载），体积更小 |
| 在 **F-Droid** 环境 / 想与另一个版本共存 | `Rayload-<version>-fdroid-arm64.apk` | 完整功能 + 独立包名（`.fdroid`），不含 GitHub 自更新，可与主包同时安装 |
| 想看演示效果、截图录屏 | `Rayload-<version>-demo-arm64.apk` | 内置演示数据，不影响真实任务 |

> **不确定就选第一个**：`full-arm64` 覆盖绝大多数现代安卓手机与平板。
> x86_64 完整版（模拟器 / x86_64 平板）需要本地自行构建 x86_64 Aria2 引擎，目前暂未纳入 CI 发布矩阵。

## 怎么判断自己的架构

- 2017 年之后的主流手机几乎都是 **arm64-v8a**。
- 模拟器（BlueStacks、MuMu、Android Studio AVD）通常是 **x86_64**；如需在 x86_64 上运行，请参考 [ANDROID.md](ANDROID.md) 从源码构建。

## 安装步骤

1. 从 [GitHub Releases](https://github.com/shiwushuifeng/Rayload/releases/latest) 下载对应 APK。
2. 若系统提示“未知来源”，在弹窗中允许浏览器/文件管理器安装应用。
3. 直接覆盖安装即可：正式版使用独立的 Rayload 发布签名；Debug 与 Release 签名不同，切换前需先卸载旧包。
4. 首次启动会走权限引导（存储、通知、电池优化豁免与局域网权限），局域网权限是设备互联与 Web 文件互传的前提。

## 命令行（Linux）

```bash
# 下载并安装（脚本会放置 ray / rayload / rayload-cli 三个入口）
curl -fsSL https://raw.githubusercontent.com/shiwushuifeng/Rayload/main/scripts/install-cli.sh | sh
```

或手动下载 `rayload-cli-v<version>-linux-x86_64.tar.gz`，解包后把其中的
`ray`、`rayload`、`rayload-cli` 放进 `PATH`。

```bash
ray status              # 查看守护进程与任务概览
ray add https://example.com/file.zip
ray watch               # 跟随进度直到完成
ray --json status       # 机器可读输出，便于脚本处理
```

## 校验下载完整性

每个矩阵 Release 都附带 `SHA256SUMS-v<version>.txt`（以及单个产物的 `.sha256` 文件）。Linux / macOS：

```bash
sha256sum -c SHA256SUMS-v<version>.txt
```

Windows（PowerShell）：

```powershell
Get-FileHash .\Rayload-<version>-full-arm64.apk -Algorithm SHA256
```

## 版本说明

- **`v1.0.5`** — 当前稳定版（提供 `Rayload-1.0.5-android-arm64-v8a.apk` 与 Linux CLI）。
- **下一个 `v*` 正式版** — 启用 4 变体 ARM64 矩阵与汇总 `SHA256SUMS-v<version>.txt`。
- 更早的 `v1.0.0`–`v1.0.4.1` 为历史稳定版。

## 系统要求

| 项 | 要求 |
| --- | --- |
| Android | 7.0（API 24）及以上 |
| 目标版本 | Android 17（API 37） |
| 架构 | `arm64-v8a`（主力 CI 发布）；`x86_64`（仅源码构建） |
| 存储 | 约 25 MB 应用本体，另需下载目标文件的空间 |
| 网络 | 下载需要联网；局域网互联与 Web 互传需同一 Wi-Fi |

---

# Download guide (English)

> The expanded 4-variant ARM64 matrix is built by the release workflow on the
> next `v*` tag. The current `v1.0.5` release predates that matrix and ships
> `Rayload-1.0.5-android-arm64-v8a.apk` and the Linux CLI.

| Device | File | Notes |
| --- | --- | --- |
| Most Android phones and tablets | `Rayload-<version>-full-arm64.apk` | LAN pairing, Web File Transfer, AI download (test) and JSON plugin engine |
| Core downloading without LAN/plugins | `Rayload-<version>-lite-arm64.apk` | Excludes LAN pairing, Web File Transfer and plugin engine; smaller install |
| F-Droid setups or side-by-side | `Rayload-<version>-fdroid-arm64.apk` | Full features with separate package ID (`.fdroid`) and no GitHub updater |
| Demos and screenshots | `Rayload-<version>-demo-arm64.apk` | Bundled sample data |

Pick `full-arm64` if unsure. The x86_64 Full build requires a locally built
x86_64 Aria2 engine and is not part of the CI release set yet. Release and debug
APKs use different signing keys; uninstall the other build before switching. The
aggregate checksum manifest is `SHA256SUMS-v<version>.txt`.

Linux CLI:

```bash
curl -fsSL https://raw.githubusercontent.com/shiwushuifeng/Rayload/main/scripts/install-cli.sh | sh
```
