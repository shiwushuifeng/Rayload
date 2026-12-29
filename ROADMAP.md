# 🗺️ Rayload 未来目标与开发路线图

Rayload 的终极愿景是：**打造 Android 平台上最纯粹、极速、可定制的开源下载器。**

## 🎯 一、 产品版本迭代计划 (Version Roadmap)

- [x] **v1.0.2**：视觉重构（长列表/两行卡片/挂机模式/悬浮球贴边/移除无效设置）。
- [x] **v1.0.3**：进阶交互与权限（首次启动向导、App 内检查更新、Cookie 导入、哈希校验、多选批量操作）。
- [x] **v1.0.4**：多端互联与扩展（双向局域网配对、远程任务、JSON 插件沙箱、`ray` CLI、F-Droid 发行准备）。
- [x] **v1.0.5**：Android 原生悬浮球、Web 文件互传、局域网**连接向导**（见 `docs/LAN_WIZARD_PLAN.md`）、**AI 下载**（自然语言查找任意可下载资源、可指定软件源、本地检测）、IPC 性能优化（Phase A）。已作为正式版发布。
- [ ] **v1.0.6**：WebDAV 下载目标（纯 Rust 实现，替代原 SMB 方案）、视觉大一统（设计系统收口）、主题定制与导入导出、Windows 桌面版（x86_64 + ARM64 安装包与便携版），详见 `docs/V1.0.6_PLAN.md`。
- [x] **v1.0.6**：CLI 命令行版（已提前随 v1.0.4 交付：YAML、守护进程、systemd、任务控制）。
- [ ] **v1.0.7**：Rayload-Video 独立版（内置 ffmpeg，支持网页视频解析）；CLI 交互式终端管理面板（`ray tui`，基于 `ratatui`，仅 `cli` feature）。
- [ ] **v1.0.8**：在线主题商店（自定义配色与 JSON 主题导入导出提前随 v1.0.6 交付）。
- [ ] **v1.0.9**：视觉大一统深化与动效打磨（核心设计系统收口提前随 v1.0.6 交付）。
- [ ] **v1.1.0**：插件生态（JSON 插件市场、规则分享与签名校验；运行时沙箱已随 v1.0.4 交付）。
- [ ] **v1.1.1**：AI 智能助手扩展（任务诊断与高级对话；基础资源搜索与下载已提前到 v1.0.5）。

## 📜 历史里程碑 (Milestones)

| 版本 | 日期 | 里程碑 |
| ---- | ---- | ------ |
| **v0.9.0-beta** | — | Rayburst 品牌时期的最后一个 Android Beta：移动端界面、系统分享、前台下载服务与本地 Aria2 JSON-RPC 基础集成。 |
| **v1.0.0** | 2026-11-09 | 正式更名为 Rayload：独立包名与签名、首次启动权限向导、DocumentsUI、FileProvider、前台服务及 27 种语言支持。 |
| **v1.0.1** | 2026-11-09 | 启用 35° 双箭头品牌 Logo，新增首启语言选择与 27 种 README 语言版本，修复系统分享与 SAF 目录选择。 |
| **v1.0.3** | 2026-11-12 | 多选批量操作、哈希校验、数据统计看板、权限中心与新手引导完善。 |
| **v1.0.4** | 2026-11-14 | 双向局域网配对与远程任务、JSON 插件权限沙箱、`ray` CLI 重构、Lite/Full/F-Droid 发行版与 x86_64 支持。 |
| **v1.0.5** | 2026-12-19 | 局域网连接向导、Web 文件互传、AI 下载、首次下载悬浮球引导、IPC 增量事件与触控热区优化；新增 Anthropic、Azure OpenAI、阿里云 DashScope 服务商。 |

## ⚙️ 二、 工程化与底层优化目标 (Engineering Goals)

- [ ] 引入 GitHub Actions 自动化构建，实现“打 Tag 即自动编译、签名并发布 Release”。
- [ ] 优化 WebView 启动性能，减少首屏白屏时间（探索 `startUpWebView` API）。
- [x] IPC Phase A (beta.8) — projected task lists, deltas and on-demand details. [Local measurements](docs/V1.0.5_PERFORMANCE.md).
- [ ] IPC Phase B — custom transport, deferred pending device measurements.
- [ ] 配置 ABI Splits，针对不同手机架构打包更小的独立 APK。
- [ ] 完善内存泄漏监控与 JS 线程性能优化。

## 🛡️ 三、 安全与隐私承诺 (Security & Privacy)

- [ ] 坚持无遥测、无账号、无广告。
- [ ] RPC 服务强制本地鉴权与局域网白名单保护。
- [ ] 插件系统引入沙盒机制与高危代码拦截。

## 🤝 四、 开源社区建设 (Community)

- [ ] 完善 `CONTRIBUTING.md`（贡献指南）和 `CODE_OF_CONDUCT.md`（行为准则）。
- [ ] 提供标准的 Issue 模板（Bug 反馈、功能请求）与 PR 合并规范。
- [ ] 建立多语言支持框架，欢迎全球开发者参与翻译。
