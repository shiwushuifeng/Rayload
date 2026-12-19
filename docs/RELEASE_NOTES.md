# Rayload v1.0.5（正式版）

- 发布日期：2026-12-19
- Git 标签：`v1.0.5`
- Android 版本：`versionName = 1.0.5`、`versionCode = 10026`
- 目标架构：`arm64-v8a`（含 `--features plugin_engine`）
- 签名证书：正式发布证书（SHA-256 `f4efa2dffcf4346bfdc4557a2f7c1ff1d8cfeeaa570328aeec9f767d05521bdb`）
- 正式发布页：https://github.com/shiwushuifeng/Rayload/releases/tag/v1.0.5

---

本版合并 v1.0.4.1 以来的全部改动，是 v1.0.5 系列的正式版本。

## 新增

- **局域网连接向导**：在「局域网设备」页提供统一的「连接设备」入口，包含本机准备检查、局域网搜索 / 扫码 / 手动地址三种方式、配对前指纹核对、90 秒远端确认等待、重试与诊断状态，以及完成后的备注、设备颜色和可选测试任务。
- **Web 文件互传**：新增独立的「Web 互传」页面，可在应用内开启服务、展示二维码与 8 位配对码、查看接收进度并添加共享文件；支持浏览器到本机的 2 MiB 分片上传（暂停、继续、失败重试）和本机到浏览器的流式下载（支持 `Range` 断点续传）。与 LAN 控制 API 共用 6767 端口，默认关闭；采用一次性配对码、内存 `HttpOnly` 会话、同源校验和路径校验。导航栏入口可在「导航栏自定义」中开关，启动向导也会展示该入口。
- **AI 下载**：支持精确查找和描述查找，包含候选列表、资源详情、确认卡片、本地检测和现有下载链路复用。AI 服务商支持 Anthropic、Azure OpenAI、阿里云 DashScope（通义千问兼容模式）与 OpenAI；旧的 Claude 配置会自动迁移为 Anthropic，已保存的密钥不会丢失。API Key 使用 Android Keystore + AES-GCM 加密保存，资源源支持添加、编辑、删除、启停、排序、Bearer 鉴权以及 GitHub Releases 附件；内置「Rayload · GitHub」预设源。
- **首次下载引导**：首次下载后显示悬浮球引导，可选择授权、拒绝或关闭；引导标记持久化保存。

## 改进

- **任务 IPC 增量更新**：拆分为 `tasks:snapshot`、`tasks:delta` 和 `task:detail` 事件，空闲任务列表负载由约 682 KB 降至 147 B，20 个活动任务场景由约 696 KB 降至约 7 KB，BT 详情使用独立负载。
- **触控热区**：紧凑任务按钮提升到 44 px 最小触控目标。
- **引导与语言**：Android 权限引导页展示 AI 下载开关（默认关闭）和「我要下载 Rayload」示例；Web 互传导航入口提示覆盖 27 种语言。

## 修复

- 修复 AI 设置中复选框被拉伸到整行高度的问题，复选框保持 20 px，所在行仍满足 44 px 触控高度。
- 修复「关于」页面在挂载时已处于显示状态却不播放入场动画、内容不可见的问题。
- 修复 Android「打开所在目录」：现在通过文件管理器打开文件所在目录，不再把目录当作文件尝试预览。
- 修复 Web 互传「发送文件」和本地导入在 Android 上遇到 `content://` 选择器 URI 时报告 `No such file or directory` 的问题：先将所选内容暂存到应用缓存，使用后清理临时文件。
- 修正 AI 提示词预设，明确三字段 `方法名 参数名:类型` 格式；AI 生成简介不再覆盖已填标题或抢占输入焦点。
- 修复 AI 搜索候选卡片的下载点击处理在 Vite 构建中的解析问题，以及 Web 互传路由编译和任务文件列表借用问题。
- 适配 Axum 0.8 的可选客户端地址提取，并修复 Windows 测试二进制的资源链接问题。

## 验证

- `pnpm lint`、`pnpm format:check`、`pnpm check:repo`、`vue-tsc --noEmit` 通过。
- 前端 `pnpm test`：107 个测试文件 / 1281 个用例通过。
- `cargo test --manifest-path src-tauri/Cargo.toml --workspace --all-targets`：445 个通过，5 个忽略，0 个失败。
- `cargo check --manifest-path src-tauri/Cargo.toml --lib` 与 Android 目标 `cargo check --lib --target aarch64-linux-android --features plugin_engine` 通过；Gradle `:app:compileUniversalReleaseKotlin` 通过。
- 发布包由 CI 触发构建并签名；APK 资产、SHA-256 与签名以 GitHub Release 为准。

## 已知问题

- 真机验收项仍需在安装本正式版后确认：AI 真实 API 联调、GitHub Releases 预设源实际检索与下载、多源优先级 / 去重 / 鉴权 / 部分源失效、Keystore 重启恢复、Android 11+ 应用可见性与存储权限、HTTP / 磁力 / 种子 / APK 安装完整流程、向导 / 深浅色 / 27 种语言 / 触控布局，以及 Lite、Full、ARM64、x86_64 兼容性。
- 本地检测受 Android 包可见性和文件访问权限约束，无法保证发现所有已安装应用及文件；描述搜索的覆盖范围取决于已配置资源源和资源元数据；远程种子沿用现有文件选择流程。

---

# Rayload v1.0.5-beta.7（预发布）

- 发布日期：2026-12-19
- Git 标签：`v1.0.5-beta.7`
- Android 版本：`versionName = 1.0.5-beta.7`、`versionCode = 10025`
- 目标架构：`arm64-v8a`（含 `--features plugin_engine`）
- 签名证书：正式发布证书（SHA-256 `f4efa2dffcf4346bfdc4557a2f7c1ff1d8cfeeaa570328aeec9f767d05521bdb`）
- 预发布页：https://github.com/shiwushuifeng/Rayload/releases/tag/v1.0.5-beta.7

---

本版合并 beta.5 之后的全部改动。

## 新增

- **局域网连接向导**：在「局域网设备」页提供统一的「连接设备」入口，包含本机准备检查、局域网搜索 / 扫码 / 手动地址三种方式、配对前指纹核对、90 秒远端确认等待、重试与诊断状态，以及完成后的备注、设备颜色和可选测试任务。
- **Web 文件互传**：新增独立的「Web 互传」页面，可在应用内开启服务、展示二维码与 8 位配对码、查看接收进度并添加共享文件；支持浏览器到本机的 2 MiB 分片上传（暂停、继续、失败重试）和本机到浏览器的流式下载（支持 `Range` 断点续传）。与 LAN 控制 API 共用 6767 端口，默认关闭；采用一次性配对码、内存 `HttpOnly` 会话、同源校验和路径校验。
- **AI 下载**：支持「我要下载 Rayload」精确查找和「帮我找找可以阅读 PDF 的软件」描述查找，包含候选列表、资源详情、确认卡片、本地检测和现有下载链路复用。支持 OpenAI 兼容接口与 Claude Messages，API Key 使用 Android Keystore + AES-GCM 加密保存，资源源支持添加、编辑、删除、启停、排序、Bearer 鉴权以及 GitHub Releases 附件；内置「Rayload · GitHub」预设源。
- **首次下载引导**：首次下载后显示悬浮球引导，可选择授权、拒绝或关闭；引导标记持久化保存。

## 改进

- **任务 IPC 增量更新**：拆分为 `tasks:snapshot`、`tasks:delta` 和 `task:detail` 事件，空闲任务列表负载由约 682 KB 降至 147 B，20 个活动任务场景由约 696 KB 降至约 7 KB，BT 详情使用独立负载。
- **触控热区**：紧凑任务按钮提升到 44 px 最小触控目标。
- **引导与语言**：Android 权限引导页展示 AI 下载开关（默认关闭）和「我要下载 Rayload」示例；相关界面文案覆盖 27 种语言。

## 修复

- 修正 AI 提示词预设，明确三字段 `方法名 参数名:类型` 格式；AI 生成简介不再覆盖已填标题或抢占输入焦点。
- 修复 AI 搜索候选卡片的下载点击处理在 Vite 构建中的解析问题，以及 Web 互传路由编译和任务文件列表借用问题。
- 适配 Axum 0.8 的可选客户端地址提取，并修复 Windows 测试二进制的资源链接问题。

## 验证

- `pnpm lint`、`pnpm format:check`、`pnpm check:repo`、`vue-tsc --noEmit` 通过。
- 前端 `pnpm test`：107 个测试文件 / 1280 个用例通过。
- `cargo test --manifest-path src-tauri/Cargo.toml --workspace --all-targets`：445 个通过，5 个忽略，0 个失败。
- 发布包由 CI 触发构建并签名；本机仅完成 beta.5 的全量 arm64 构建验证，beta.7 发布包以 CI 结果为准。

## 已知问题

- 本版尚未完成真机验收：AI 真实 API 联调、GitHub Releases 预设源实际检索与下载、多源优先级 / 去重 / 鉴权 / 部分源失效、Keystore 重启恢复、Android 11+ 应用可见性与存储权限、HTTP / 磁力 / 种子 / APK 安装完整流程、向导 / 深浅色 / 27 种语言 / 触控布局，以及 Lite、Full、ARM64、x86_64 兼容性仍待验证。
- 本地检测受 Android 包可见性和文件访问权限约束，无法保证发现所有已安装应用及文件；描述搜索的覆盖范围取决于已配置资源源和资源元数据；远程种子沿用现有文件选择流程。

---

# Rayload v1.0.5-beta.5（预发布）

- 发布日期：2026-12-16
- Git 标签：`v1.0.5-beta.5`
- Android 版本：`versionName = 1.0.5-beta.5`、`versionCode = 10024`
- 目标架构：`arm64-v8a`（含 `--features plugin_engine`）
- 签名证书：正式发布证书（SHA-256 `f4efa2dffcf4346bfdc4557a2f7c1ff1d8cfeeaa570328aeec9f767d05521bdb`）
- 预发布页：https://github.com/shiwushuifeng/Rayload/releases/tag/v1.0.5-beta.5

---

## 修复与交互改进

- **Android 返回键优先级**：先关闭最上层确认弹窗、BT/媒体选择弹窗，再处理任务详情、添加任务等覆盖层，最后才清除批量选择或处理页面导航，避免弹窗未关闭时误清选择或退出应用。
- **滑动误触**：被滚动或拖拽打断的手势（`touchcancel`）只取消当前滑动并抑制后续点击，不再删除远程任务或误触发暂停/继续；远程任务删除前增加确认。
- **虚拟列表拖拽排序**：拖拽开始时冻结当前可见窗口，按完整任务列表中的稳定 GID 计算新顺序，修复在长列表深处拖动时错位或改到无关任务；批量选择模式下禁用拖拽。
- **继续任务反馈**：`resume-all`、批量继续、`Speedometer` 与托盘菜单统一使用新的 `showResumeResult`，区分已恢复、等待文件选择和失败数量，全部被阻塞或失败时不再提示成功；任务列表查询失败会提示错误，不再伪装成空队列。
- **并发弹窗与监听**：添加任务弹窗打开或退场期间，自动到来的 BT/媒体选择提示保持排队；离开 LAN 设备页时若 `lan:unpaired` 监听尚未注册完成，会立即释放，避免监听泄漏。

## 验证

- `pnpm check:repo`、`pnpm format:check`、`pnpm lint`、`vue-tsc --noEmit`、`pnpm test` 与 Vite 生产构建全部通过（103 个测试文件 / 1247 个用例）。
- 新增/更新的回归测试覆盖滑动取消、虚拟列表拖拽全量顺序、弹窗返回键、任务继续结果统计和查询失败传播。

## 已知问题

- 上轮代码审查中的紧凑任务按钮触控区域（26px/24px 等，建议 44px 独立热区）本版未调整，留待后续版本处理。
- 尚未在真机上验收手势取消、系统返回键、大字体与横竖屏切换；发布包由 CI 构建并签名，本地未生成设备安装包。

---

# Rayload v1.0.4.1（正式版）

> v1.0.4 系列的正式版。此前所有 `beta*` 标签均为测试版本。

### 为什么是 1.0.4.1 而不是 1.0.4

- 早期的 `v1.0.4` 已经以稳定版发布过，后来因为前端问题偏多，在 GitHub 上更名
  为 “Rayload v1.0.4 Beta” 并标记为 pre-release——它实际承担了 `beta1` 的角色。
- 新的正式版如果继续用 `1.0.4`，就会和那个 Beta 撞名，用户无法区分「旧 Beta」
  与「新正式版」。
- 因此本次改号为 **1.0.4.1**：`1.0.4` 系列不变，第四位表示修复后的正式版。
  旧的 `v1.0.4` 标签与 Release 已删除，避免两个 1.0.4 并存。
- 技术说明：Cargo 与 Tauri 都要求 semver，四段式不能直接写进 `Cargo.toml`
  / `tauri.conf.json`。crate 版本保持 `1.0.4`，Android 的 `versionName` 由
  `RAYLOAD_VERSION_NAME` 注入为 `1.0.4.1`；应用内显示的版本号来自
  `package.json`，同样是 `1.0.4.1`。

## 中文

### 本版包含的全部内容（含测试版）

`v1.0.4-beta2` 到 `v1.0.4-beta8` 是这一轮的全部测试迭代。为方便安装，它们的
改动已**全部并入本版**，不需要逐个装测试包。下面按主题合并列出。

#### 一、下载与任务

- **真机滑动**：左滑删除、右滑暂停/继续（本地）或推回本机（远程）。根因是
  Android WebView 在滚动接管时发 `pointercancel` 掐断手势，改为触摸事件驱动、
  横向锁定瞬间抢回手势，越过阈值的 `touchcancel` 按完成处理。
- **已完成任务右滑分享**，与卡片菜单的「分享文件」一致。
- **离线设备删除幂等**：不再报 `lan_` 错误，并清理该设备遗留任务。
- **远程任务离线可删**：设备离线时从本机列表移除并说明，不再提示"目标设备离线"。
- **统计快捷入口**：清理下载缓存（孤儿 `.aria2` + 应用缓存，报告释放大小）、
  存储空间分析（下载 / 缓存 / 应用数据 / 临时文件 / 可用空间）。
- **已完成 APK 一键安装**（FileProvider + `REQUEST_INSTALL_PACKAGES`），音视频
  完成后可「预览」交给系统播放器。

#### 二、高级校验系统

- 七种算法：MD5 / SHA-1 / SHA-256 / SHA-512 / BLAKE3 / SM3 / CRC32，单次读盘全部
  算完；用户只勾选需要的算法，未启用不计算。
- **SQLite 哈希缓存**：以「路径 + 大小 + 修改时间」为键、每个算法一行，未变化的
  文件直接命中；新开算法只补算缺的部分；设置里可一键清空。
- **下载后自动校验**：总开关 + 分类过滤 + 允许/拒绝规则（通配符或正则），允许
  规则可覆盖更宽的拒绝规则，在线查询默认只针对 GitHub 来源。
- **在线查询**：先读 GitHub Release 资产自带的 digest，再查 CIRCL Hash Lookup。
- **校验界面**：期望值粘贴即比对（对勾/叉）、运行中可取消、导出 `.sha256` 形式
  的校验文件、BT 多文件任务逐个文件计算。

#### 三、插件

- **导入链路修复**：Android 文件选择器返回 `content://` URI，后端 `std::fs` 读不
  了，导致外部插件一律导入失败。改为前端按 URI 读字节、后端按字节解析。
- **文件名归一**：`tool.zip` / `tool.sh` / `tool.json` 统一落盘为 `tool.json`（此前
  只接受 `.json`，一律报「无法导入该插件清单」）。
- **脚本入口隔离**：`main.sh` 落盘为 `<清单名>.main.sh`，两个 ZIP 不再互相覆盖。
- **脚本插件协议**：必须按行 JSON 长驻应答；原测试脚本打印一次就退出，宿主报
  `plugin closed stdout without answering`，已修正。
- **导入失败显示后端真实原因**，不再吞成固定文案。

#### 四、界面与布局

- **设备配色统一**：按设备身份派生唯一色相，设置页图标、任务彩条、详情页、取色器
  四处完全一致；取消撞色渐变，卡片背景改为设备色本身的淡色。
- **设置页**：<768px 顶部横向 Tab + 卡片流，手机改为分隔行不再一项一卡；平板竖屏
  保持两列（此前 768–900px 会出现「Tab + 列表」叠层）；保存/放弃改为底部停靠条。
- **校验设置独立成页**，与「高级」「插件管理」平级。
- **宽屏统一限宽** 1120px 居中；底栏改单行横向滚动；平板下「全部设备」的实时速度
  与近七天趋势并排。
- **进度条美化**：内阴影轨道、渐变填充、顶部高光、运行中流光（`reduced-motion` 关闭）。
- **详情页**：纯 HTTP/HTTPS 任务不再渲染空的「节点」「Tracker」面板；紧凑远程卡片
  只留一个动作、设备徽标上限 16%，把宽度让给文件名；「文件详情」固定到行尾。
- **屏幕方向**改为 `fullUser`，跟随系统（含旋转锁）。

#### 五、平板端修复（beta8 之后）

- **设置项超出屏幕**：所有表单此前写死 `label-width="260px"`，平板竖屏时右侧控件
  被挤出屏幕；现在标签列随视口收缩（96 / 150 / 200 / 260px）。
- **安卓桌面图标选择框过宽**：Naive UI 下拉框默认 `width: 100%` 覆盖了
  `fit-content`，现在宽屏上限 320px，手机上仍是满宽。
- **校验值溢出**：同时勾选多种算法时 SHA-512 这类 128 字符摘要会撑开行，现在按字
  符换行。

#### 六、命令行（ray CLI）

这一版把 CLI 做成真正可脚本化的工具：

- **稳定退出码**：0 成功 / 1 通用失败 / 2 用法错误 / 3 守护进程未运行或无响应 /
  4 没有匹配的任务 / 5 凭据被拒绝。
- **全局参数**：`--json`、`-q/--quiet`、`--color auto|always|never`。
- **批量添加**：`ray add` 支持多 URL 或 `--input-file`，跳过空行与 `#` 注释，单个
  失败不影响其余但整体非零退出。
- **选择器**：`pause` / `resume` / `rm` 支持完整 GID、至少 4 位唯一前缀或 `all`。
- **新增 `ray watch`**：持续刷新直到全部结束，`--interval-ms` 调频率，`--json` 每拍
  一行。
- **JSON 稳定化**：输出带 `schemaVersion`；错误分类（连接 / 超时 / 认证）分别处理。

```bash
ray add https://a.example/x.zip https://b.example/y.zip
printf '%s\n' https://a https://b | ray add --input-file -
ray watch --interval-ms 500
ray pause all
```

#### 七、其它

- 引导页删除「默认下载路径」输入框。
- 传输卡片溢出修复（碎片图首帧负宽度）。
- 新增文案经批处理脚本写入全部 27 种语言。

### 安装

- 包名 `com.shiwushuifeng.rayload`，versionName **`1.0.4.1`**，versionCode `10016`
- arm64-v8a / x86_64，F-Droid 变体为 `com.shiwushuifeng.rayload.fdroid`
- minSdk 24，targetSdk 37，V2 签名（`CN=Rayload, O=shiwushuifeng, C=CN`）
- 可直接覆盖 `v1.0.4-beta8` 与旧 `v1.0.4`，无需卸载

### 发布方式

本版由 GitHub Actions 从 tag 构建并签名（见 `.github/workflows/release.yml`），
工具链由 `rust-toolchain.toml` 与 `.node-version` 锁定。工作流以 tag 名作为版本
来源，因此四段式版本号无需写进 `Cargo.toml`。
## English

### Everything in this release (test builds included)

`v1.0.4-beta2` through `v1.0.4-beta8` were the test iterations for this cycle.
Their changes are **folded into this release**, so there is no need to install
each test package. Grouped by area:

#### Downloads and tasks

- **Real-device swipe**: left deletes, right pauses/resumes locally or sends a
  remote task back to this device. Root cause: Android WebView fires
  `pointercancel` when the scroller takes over, which killed the gesture mid-way.
  Touch events now drive the row and claim the gesture at the horizontal lock.
- Finished local tasks share through a right swipe, matching the card menu.
- Removing an offline device is idempotent: no more `lan_` errors, and its
  leftover tasks are cleaned up.
- A remote task can be dismissed while its device is offline, with an explicit
  note instead of "target device offline".
- Statistics shortcuts clear the download cache (orphaned `.aria2` files plus
  the app cache, reporting the freed size) and analyse storage usage.
- Finished APKs install through the system installer; audio and video open in the
  system player from a Preview action.

#### Advanced checksum system

- MD5, SHA-1, SHA-256, SHA-512, BLAKE3, SM3 and CRC32 in one pass over the file;
  only the algorithms the user enables are computed.
- **SQLite digest cache** keyed by path, size and mtime, one row per algorithm, so
  an unchanged file returns instantly and a new algorithm only fills the gap.
- **Verify after download** with a master switch, a category filter and
  allow/deny rules (wildcard or regex); an allow rule overrides a broader deny.
- **Published-digest lookup**: GitHub release metadata first, then CIRCL.
- Match/mismatch against a pasted value, cancel while running, export a checksum
  file, and per-file checks for multi-file torrents.

#### Plugins

- **Import repair**: Android hands the WebView a `content://` URI that `std::fs`
  cannot open, so every external import failed. The WebView now reads the bytes
  and the backend inspects them.
- Import names normalise to `<stem>.json`; `.zip` and `.sh` used to be rejected
  with the generic "cannot import this plugin manifest".
- Script entries are namespaced (`<manifest>.main.sh`) so two archives shipping
  `main.sh` no longer overwrite each other.
- Script plugins must answer the newline-delimited JSON protocol; the old test
  script printed once and exited, which the host rejects.
- Import failures now surface the backend reason.

#### Interface and layout

- **One device accent**: derived from the device identity, identical in settings,
  the task rail, the detail page and the color picker; the contrasting gradient
  is gone and the card wash uses the device color itself.
- **Settings**: below 768px a horizontal tab strip replaces the group list and
  phones get dense rows; tablet portrait keeps two columns (768–900px used to
  stack a second navigation); save/discard moved to a bottom dock.
- Checksum settings are their own page, a peer of Advanced and Plugin management.
- Wide screens cap at 1120px and centre; the bottom bar scrolls in one row; the
  tablet speed and seven-day charts sit side by side.
- Progress bars restyled: inset track, gradient fill, top highlight and an active
  sheen (disabled under reduced motion).
- Plain HTTP/HTTPS tasks no longer render empty Peers and Trackers cards; compact
  remote rows keep one action and cap the badge at 16%; detail action pinned right.
- Orientation follows the system (`fullUser`).

#### Tablet fixes after beta8

- **Settings overflow**: every form hardcoded `label-width="260px"`, pushing the
  control past the right edge in tablet portrait. The label column now shrinks
  with the viewport (96 / 150 / 200 / 260px).
- **App-icon selector too wide**: Naive UI selects default to `width: 100%`,
  overriding `fit-content`; capped at 320px on wide screens.
- **Checksums overflowed**: 128-character digests stretched the row past the
  viewport; they now wrap inside it.

#### Command line (ray CLI)

- Stable exit codes: 0 ok, 1 general, 2 usage, 3 daemon down or unresponsive,
  4 no task matched, 5 credentials rejected.
- Global `--json`, `-q/--quiet` and `--color auto|always|never`.
- `add` takes several URLs or reads a file/stdin, skips comments, reports per-URL
  results and still exits non-zero when any URL failed.
- `pause`/`resume`/`rm` accept a GID prefix or `all`.
- New `watch` command follows progress until tasks finish.
- JSON payloads carry `schemaVersion`; connection, timeout and auth failures are
  classified separately.

#### Other

- The onboarding engine page no longer shows a default download path box.
- The transfer card no longer overflows (negative piece-map canvas width).
- New copy was written into all 27 locales by a batch script.

### Build

`com.shiwushuifeng.rayload`, versionName **`1.0.4.1`**, versionCode `10016`,
arm64-v8a and x86_64; the F-Droid variant is
`com.shiwushuifeng.rayload.fdroid` with the same version and can coexist.
minSdk 24, targetSdk 37, V2 signed (`CN=Rayload, O=shiwushuifeng, C=CN`).
Installs over `v1.0.4-beta8` and the old `v1.0.4` without uninstalling.

### How it is published

GitHub Actions builds and signs this release from the tag
(`.github/workflows/release.yml`), with the toolchain pinned by
`rust-toolchain.toml` and `.node-version`. The workflow takes the version from
the tag name, which is why a four-part version never has to be written into
`Cargo.toml`.

# Rayload v1.0.4 Beta 8

> v1.0.4 系列**收官测试版**。验收通过后版本号进入 v1.0.5。

## 中文

### 版本关系：之前那些测试版到底在哪

| 版本 | 状态 | 说明 |
| --- | --- | --- |
| `v1.0.4`（GitHub 上现名 “Rayload v1.0.4 Beta”） | 已发布，**预发布** | 当初按稳定版发布；因前端问题偏多，已在 GitHub 上更名为 Beta 并标记为 pre-release。它承担了 `beta1` 的角色，所以没有单独的 `beta1` 标签 |
| `v1.0.4-beta2` / `beta3` | 已发布，预发布 | 两者都在 GitHub 建过 Release（分别为 “Rayload v1.0.4 Beta 2” 与 “Rayload v1.0.4 Beta 3 — Final Test”） |
| `v1.0.4-beta4` / `beta5` / `beta6` | 仅本机 | 只交付了本机 APK，没有对外发布 |
| `v1.0.4-beta7` | 仅本机 | 未对外发布；其全部内容（模块 1–4 新功能）已包含在 beta8 |
| `v1.0.4-beta8` | **本次（收官）** | beta7 + 真机反馈修复 + 插件导入链路修复 |

换句话说：**beta8 = beta7 + 真机反馈修复 + 插件导入修复**，而 beta7 = beta4~beta6 的合并成果 + 模块 1~4 新功能。beta7 与 beta4~beta6 都没有对外发布过，本版是它们第一次也是唯一一次对外交付。

### beta7 → beta8：真机反馈修复（12 项）

**交互**

- 左右滑动真机失效：根因是 Android WebView 在滚动接管时发 `pointercancel`，中途掐断手势。改为 `touchstart/touchmove/touchend` 驱动，`touchmove` 用非 passive 监听，横向锁定瞬间 `preventDefault` 抢回手势；越过阈值的 `touchcancel` 按完成处理而不是弹回。
- 卡片「文件详情」动作固定到行尾（原先紧贴文件名）。
- 设置页保存/放弃改为**底部停靠条**，滚动时始终可达。
- 已完成本地任务右滑分享（与卡片菜单一致）。

**配色**

- 设备颜色改为**单一扁平 hex 值**：未设置时按设备身份（FNV-1a 哈希）派生唯一色相，设置后取用户所选原值。设置页图标、任务彩条、详情页、**取色器**四处完全一致（此前取色器显示蓝色、列表粉色、详情绿色，是因为各处用了不同的哈希回退）。
- 取消撞色渐变，卡片背景改为设备色本身的 10% 淡色。

**布局**

- 设置页断点统一到 768px：平板竖屏保持两列，不再出现「横向 Tab + 纵向列表」叠层。
- 手机设置改为分隔行，去掉每项卡片外壳，整页高度明显下降。
- 平板下「全部设备」的实时速度与近七天趋势**并排**（≥900px，1:1）。
- 统计磁贴与看板沿用 1120px 限宽居中。

**功能**

- 校验设置**独立成页**（与「高级」「插件管理」平级）。
- 屏幕方向 `sensor` → **`fullUser`**，跟随系统（含旋转锁）。
- 进度条视觉升级：内阴影轨道、渐变填充、顶部高光、运行中流光（`reduced-motion` 关闭）。
- 离线设备删除**幂等**：不再报 `lan_` 错误，并清理该设备遗留任务。
- 校验值粘贴提示更新为七种算法 + 可选 `sha256:` 前缀。

**插件（重要）**

- 导入根本跑不通：Android 文件选择器返回 `content://` URI，后端 `std::fs::read` 读不了。现在前端按 URI 读字节、后端按字节解析；普通路径仍走路径读取。
- 文件名归一：`tool.zip` / `tool.sh` / `tool.json` 统一落盘为 `tool.json`（此前只接受 `.json`，一律报「无法导入该插件清单」）。
- 脚本入口按清单名隔离（`main.sh` → `<清单名>.main.sh`），两个 ZIP 不再互相覆盖。
- 声明脚本运行时但缺 `main.sh` 时明确报错。
- 脚本插件改为**行 JSON 长驻协议**（原来的测试脚本打印一次就退出，宿主报 `plugin closed stdout without answering`）。
- 导入失败显示后端真实原因，不再吞成固定文案。

### beta6 → beta7：新功能（已含在 beta8 中）

- **校验系统**：MD5 / SHA-1 / SHA-256 / SHA-512 / BLAKE3 / SM3 / CRC32 七算法单次读盘；SQLite 哈希缓存（路径 + 大小 + mtime，每算法一行）；可取消；导出校验文件；BT 多文件逐个计算；GitHub Release digest → CIRCL 在线查询；下载后自动校验（分类过滤 + 允许/拒绝规则）。
- **布局**：设置页移动端横向 Tab + 卡片流；宽屏统一限宽居中；底栏单行横向滚动。
- **详情与功能**：删除引导页默认路径框；统计快捷入口换成「清理下载缓存 / 存储空间分析」；已完成 APK 一键安装、音视频预览；传输卡片溢出修复。
- **语言**：新增文案经批处理脚本写入全部 27 种语言。

### 变体

| 变体 | 包名 | ABI | 说明 |
| --- | --- | --- | --- |
| full-arm64 | `com.shiwushuifeng.rayload` | arm64-v8a | 完整功能（局域网 + 插件引擎） |
| lite-arm64 | `com.shiwushuifeng.rayload` | arm64-v8a | 精简版，不含插件引擎与局域网 |
| fdroid-arm64 | `com.shiwushuifeng.rayload.fdroid` | arm64-v8a | F-Droid 构建，独立包名可共存 |
| full-x86_64 | `com.shiwushuifeng.rayload` | x86_64 | 模拟器 / x86_64 设备 |
| demo-arm64 | `com.shiwushuifeng.rayload` | arm64-v8a | **展示版**，内置演示数据，用于截屏与演示 |

### 安装

- versionName `1.0.4-beta8`，versionCode `10014`
- minSdk 24，targetSdk 37
- V2 签名（`CN=Rayload, O=shiwushuifeng, C=CN`），可直接覆盖 beta6/beta7

## English

### Version map

`v1.0.4` was published as a stable release and has since been renamed to
"Rayload v1.0.4 Beta" and marked as a pre-release, because the front end needed
too much polish; it effectively serves as `beta1`, which is why there is no
separate `beta1` tag. `beta2` and `beta3` are public pre-releases. `beta4`–`beta6`
were local test packages only, and `beta7` was never published either — its entire
content is included here. **`beta8` is beta7 plus every device-review fix** and the
plugin import repair, and it is the only public build of that work.

### Fixed since beta7

- Swipe now runs on touch events with a non-passive move listener; an interrupted
  gesture past the threshold completes instead of snapping back.
- Card "file details" action pinned to the right edge; settings save/discard
  moved to a bottom dock.
- One flat device color from the device identity, identical in settings, the
  color picker, the task rail and the detail page; the contrasting gradient is
  gone.
- Settings keep two columns on tablet portrait (single 768px breakpoint); phones
  get dense rows; tablet charts sit side by side.
- Checksum settings are their own page; orientation follows the system
  (`fullUser`); progress bars restyled; removing an offline device is idempotent.
- Plugin import works: `content://` URIs are read by the WebView and handed over
  as bytes, import names normalize to `.json`, script entries are namespaced,
  scripts must speak the line-JSON protocol, and failures show the real reason.

### New in beta7 (included)

Seven-algorithm checksum system with SQLite cache, cancellation, export, torrent
per-file checks and published-digest lookup; responsive settings and statistics;
storage tools; APK install and media preview; 27 locales updated.

### Build

versionName `1.0.4-beta8`, versionCode `10014`, minSdk 24, targetSdk 37, V2 signed.

# Rayload v1.0.4 Beta 7

> 当时计划作为 **v1.0.4 系列的最后一个测试版**；后续因真机反馈继续修复，
> 最终由 `v1.0.4-beta8` 收官，本版未曾对外发布。

## 中文

### 为什么中间跳过了好几个 beta 号

- `v1.0.4` 当初是直接作为稳定版发布的，所以 `beta1` 从未存在过。
- `beta2`、`beta3` 是内部迭代，产物归档在 `release/archive/` 里，说明见下文。
- `beta4`、`beta5`、`beta6` 只在本机交付过测试 APK，没有在 GitHub 上建 Release，
  因此仓库里看不到它们的发布记录。
- 本次把 `beta4` → `beta6` 的全部改动与 `beta7` 的新功能合并成一个可验收的
  构建，避免你还要逐个装五个包来确认。
- **明确一点：这是最后一个测试版。** 再往后就是 v1.0.5 的正式开发。

### 交互与逻辑

- 真机滑动失效已定位并修复：手势改为 12px 死区、1.2 倍轴向优势比，长按只在
  手指静止时触发、移动 8px 即取消，指针捕获改到横向锁定之后才取，并补上
  `lostpointercapture` 兜底。左滑删除，右滑暂停/继续（本地）或推回本机（远程）。
- 已完成本地任务右滑触发系统分享，与卡片菜单的「分享文件」一致。
- 设备配色统一到单一来源：设置、列表、卡片都走同一个解析函数，不再出现
  「设置里选的颜色和卡片不一致」。
- 纯 HTTP/HTTPS 任务详情页不再渲染空的「节点」「Tracker」面板。
- 紧凑远程卡片只保留一个右侧动作，设备徽标宽度上限从 26% 降到 16%，文件名
  拿到更多空间；「推送到本机」改由右滑与详情页提供。

### 响应式布局

- 设置页在 768px 以下改为顶部横向 Tab（账户 / 下载 / 外观 / 高级）+ 分组卡片流；
  768px 以上保持两列，右栏限宽 860px 并居中。
- 宽屏下统计磁贴、看板各区块与任务列表统一 1120px 限宽居中。
- 底栏不再换行：改为单行横向滚动。

### 高级校验系统

- 七种算法：MD5、SHA-1、SHA-256、SHA-512、BLAKE3、SM3、CRC32，可在
  设置 → 高级 → 校验 里逐个开关，详情页只计算已启用的算法。
- SQLite 哈希缓存以「路径 + 大小 + 修改时间」为键、每个算法一行，未变化的文件
  直接命中缓存，新开算法只补算缺的部分，设置里可一键清空。
- 下载后自动校验总开关 + 分类过滤；允许/拒绝规则支持通配符与正则，允许规则可
  覆盖更宽的拒绝规则；在线查询默认只针对 GitHub 来源。
- 在线查询链路：先读 GitHub Release 资产自带的 digest，再查 CIRCL Hash Lookup。
- 校验界面：期望值粘贴即比对（对勾/叉）、运行中可取消、可导出 `.sha256` 形式的
  校验文件、BT 多文件任务支持逐个文件计算。

### 详情与功能补全

- 引导页引擎页删除了「默认下载路径」输入框。
- 统计数据页快捷入口换成「清理下载缓存」（清理孤儿 `.aria2` 控制文件与应用缓存，
  并报告释放大小）与「存储空间分析」（下载目录、缓存、应用数据、临时文件与
  可用空间）。
- 已完成的 `.apk` 增加「安装应用」，通过 FileProvider + `REQUEST_INSTALL_PACKAGES`
  打开系统安装程序；音频/视频增加「预览」，交给系统播放器。
- 传输卡片溢出修复：碎片图在首帧容器宽度为 0 时会算出负的画布宽度，导致残留
  过宽画布；现在有宽度保护，各层容器补齐 `min-width: 0`。

### 安装信息

- 包名 `com.shiwushuifeng.rayload`，`versionCode 10013`，`versionName 1.0.4-beta7`
- ABI：`arm64-v8a`，minSdk 24，targetSdk 37
- 签名：V2，`CN=Rayload, O=shiwushuifeng, C=CN`

## English

### Why several beta numbers are missing

- `v1.0.4` shipped directly as a stable release, so `beta1` never existed.
- `beta2` and `beta3` were internal iterations archived under `release/archive/`.
- `beta4`, `beta5` and `beta6` were only delivered as local test APKs and never
  got a GitHub release, which is why they are not visible here.
- This build folds every `beta4` → `beta6` change together with the new
  `beta7` work into one verifiable package.
- **This is the last test build.** Development continues in v1.0.5.

### Interaction and logic

- Real-device swipe fixed: 12px dead zone, 1.2 axis dominance, long press only
  while the finger rests and cancelled at 8px, pointer capture taken after the
  horizontal lock, plus `lostpointercapture` recovery. Left deletes, right
  pauses/resumes or sends the task back to this device.
- Finished local tasks share through a right swipe, matching the card menu.
- Device accent now resolves through one helper, so settings, list and cards
  always agree.
- Plain HTTP/HTTPS tasks no longer render empty Peers and Trackers panels.
- Compact remote rows keep one action and cap the device badge at 16% width.

### Responsive layout

- Settings switch to a horizontal tab strip plus section cards below 768px; the
  right pane is capped at 860px and centered above that.
- Statistics tiles and dashboard sections share the 1120px task-list cap.
- The bottom bar is a single horizontally scrolling row again.

### Advanced checksum system

- MD5, SHA-1, SHA-256, SHA-512, BLAKE3, SM3 and CRC32, each toggled in
  Settings → Advanced → Checksums; the detail page computes only enabled ones.
- SQLite cache keyed by path, size and mtime, one row per algorithm, cleared from
  settings.
- Optional verification after download with a category filter, allow/deny rules
  (wildcard or regex) and published-digest lookup limited to GitHub sources.
- Lookup order: GitHub release metadata, then CIRCL Hash Lookup.
- Match/mismatch against a pasted value, cancel while running, export a checksum
  file and per-file calculation for multi-file torrents.

### Detail and feature completion

- The onboarding engine page no longer shows the default download path box.
- Statistics shortcuts became Clear download cache and Storage space analysis.
- Finished APKs install through the system installer; audio and video open in the
  system player from a Preview action.
- Transfer card overflow fixed by guarding the piece-map canvas width and adding
  `min-width: 0` down the container chain.

### Build

- `com.shiwushuifeng.rayload`, versionCode 10013, versionName 1.0.4-beta7
- ABI `arm64-v8a`, minSdk 24, targetSdk 37
- V2 signed with `CN=Rayload, O=shiwushuifeng, C=CN`

# Rayload v1.0.4 Beta 2

## 中文

Rayload `v1.0.4 Beta 2` 新增局域网设备互联与多设备数据视图，并拆分出
轻量版、完整版与 F-Droid 版三个构建变体。

### 局域网设备

- 新增双向配对：接收端弹出包含发起方设备名与公钥指纹的确认框，双方确认后
  互相保存；任意一方都能推送任务和查看统计。
- 新增“局域网设备”页面：可设置本机名称、配对账号密码，支持扫码添加、
  扫描局域网与手动输入地址三种配对方式。
- 已配对设备支持在线状态检测、备注、手动移除与凭据保存。
- 新建任务弹窗新增“目标设备”下拉框。选择其他设备后，链接通过局域网
  直接推送到该设备，本机不创建任务；选择“本机”时行为不变。
- 目标为远端设备时隐藏代理、Cookie 等高级选项，并提示在目标设备上配置。

### 多设备任务与统计

- 任务列表同时展示本机与已配对设备的远程任务，远程任务支持暂停、继续
  与删除，设备离线时状态降级显示。
- 数据统计页新增“本机”与“全部设备”两个 Tab。全部设备视图汇总各设备的
  实时下载速度与活动任务数。

### 插件与权限

- 规则插件运行在宿主中介的 JSON 沙箱内：不执行任意代码，所有网络请求都经过
  权限与域名白名单校验；脚本插件仍需显式确认高风险提示。
- 插件清单新增 `permissions` 权限作用域：`network`、`cookies`、
  `modify_headers`、`read_clipboard`；`network` 必须配合 `allowedDomains`
  使用，`cookies` 必须同时声明 `network`。
- 导入插件时按风险分级展示权限：常规权限绿色，Cookie 与剪贴板权限红色
  高亮，必须勾选“我已知晓风险”才能导入；规则插件与脚本插件显示不同的
  第三方风险提示。
- Rust 宿主在执行时再次校验声明与授权交集，逐请求校验域名，强制剥离
  `Cookie`、`Host`、`Content-Length` 等头部；未授予 `cookies` 时的任何
  Cookie 头都会被移除。
- 新增 `plugin.schema.json` 与中英双语 `PLUGIN_DEVELOPMENT_GUIDE.md`，
  包含完整 Schema、POST 提取码示例、`{{password}}` 变量注入与脚本协议说明。
- 内置示例插件改为下载 Rayload 自身安装包，自动匹配当前 ABI 的最新 Release。

### 无界面 CLI

- `ray` / `rayload` 重建为终端下载控制台：YAML 配置、交互式 `ray init`、
  后台守护进程、systemd 安装、树状状态、任务增删暂停、日志跟踪、设备审批
  与 `--json` 自动化输出。
- 新增 `ray add/list/pause/resume/rm/log/plugin list` 与
  `ray -d pending/allow/reject`。
- 简写命令统一为 `ray -s`、`ray -a`、`ray -c`、`ray -d`；`ray -d list` 与
  `ray -s` 使用 ANSI 彩色树状图，在线绿色、离线红色。
- `ray start` 默认后台常驻并写入 `<data-dir>/rayload.log`，`ray log -f` 可实时跟踪；
  `ray start --foreground` 保持终端前台，`ray start --restart` 先停旧进程。
  `ray install` 注册 systemd 开机自启服务。

### 合规与引导

- 首次启动向导新增《用户使用协议》与《隐私政策》强制勾选，未同意时无法
  完成向导。
- 关于页新增中英双语免责声明；README 顶部新增声明区块。
- 设置重组：下载、BitTorrent、ED2K、网络合并为“下载器”设置，文件分类
  独立成页；导航栏自定义与悬浮球开关迁入向导并附带说明。

### 修复

- 修复局域网设置页与局域网设备页无法滑动的问题。
- 修复多端口设备在局域网列表中被拆分为多条记录的问题，改为按设备指纹聚合。
- 修复文件详情二级页面文件名过长时显示不全的问题。
- 修复全部设备统计缺少历史总量与折线图的问题。
- 修复无界面 CLI 主机无法删除已完成远程任务的问题。
- 修复空密码保存会清空管理账号、取消配对未清理对端状态、轮询失败静默无提示
  的问题。

### 安全加固

- 配对改为一次性凭证交换反向公钥，不再传输管理密码；取消或拒绝会立即作废凭证。
- 局域网任务推送限制在下载根目录内，并记录来源 IP、URL 与任务元数据审计日志。
- 插件请求按声明与授权交集执行，逐请求校验域名，强制剥离 `Cookie`、`Host`、
  `Content-Length` 等请求头；未授权 Cookie 永远不会注入。

### 构建与更新

- 新增 `lite`、`full`、`fdroid` 三个构建变体；局域网功能仅随 `full` 提供。
- 新增 x86_64 发行包，固定使用 `full` 特性集，供 x86 设备与模拟器安装。
- 发行产物统一命名为 `Rayload-v1.0.4-lite-arm64.apk`、
  `Rayload-v1.0.4-full-arm64.apk`、`Rayload-v1.0.4-full-x86_64.apk`、
  `Rayload-v1.0.4-fdroid-arm64.apk` 与
  `rayload-cli-v1.0.4-linux-x86_64.tar.gz`。
- F-Droid 版使用独立包名 `com.shiwushuifeng.rayload.fdroid` 与独立启动
  快捷方式，可与 GitHub 版并存安装。
- F-Droid 版彻底移除 GitHub 自更新：不加载更新插件，更新检查命令直接
  返回“由 F-Droid 客户端提供更新”，设置页仅显示说明文案。

### 构建信息

- 版本：`1.0.4`
- 目标 API：37（Android 17）
- 最低 API：24（Android 7）
- 生产 ABI：`arm64-v8a`、`x86_64`（完整版）
- 发行版：Lite、Full、F-Droid、Linux CLI

## English

Rayload `v1.0.4 Beta 2` adds LAN device pairing and multi-device views, and splits the
Android build into lite, full and F-Droid variants.

### LAN devices

- Mutual pairing: the receiver shows the initiator name and public-key
  fingerprint, both sides confirm, and either device can push tasks or read
  statistics afterwards.
- A new LAN devices page configures the local name and host credentials, with QR
  scanning, subnet discovery and manual IP/password pairing.
- Trusted devices show online status, support notes and can be removed cleanly.
- The new-task dialog gains a target-device selector. Choosing another device
  hands the link off over the LAN without creating a local task; “This device”
  keeps the existing behavior.
- Proxy, Cookie and other advanced options are hidden for remote targets, with
  guidance to configure them on the target device.

### Remote tasks and statistics

- The task list shows remote tasks from paired devices next to local tasks,
  with pause, resume and remove actions and an offline fallback state.
- Statistics gains “This device” and “All devices” tabs, the latter showing
  live speed and active task counts for every paired device.

### Plugins and permissions

- Rule plugins run in a host-mediated JSON sandbox with no arbitrary code
  execution; every network request is permission-checked and domain-limited.
  Script plugins remain available behind an explicit high-risk warning.
- Plugin manifests declare `permissions` scopes: `network`, `cookies`,
  `modify_headers` and `read_clipboard`. `network` requires `allowedDomains`;
  `cookies` requires `network` as well.
- The import dialog grades permissions by risk: normal scopes in green,
  Cookie and clipboard access highlighted in red. High-risk and script
  imports require an explicit "I understand the risk" checkbox.
- The Rust host intersects declared and granted permissions at runtime,
  validates every request host and strips `Cookie`, `Host`,
  `Content-Length`, `Connection`, `Transfer-Encoding` and
  `Proxy-Authorization` headers unconditionally.
- New `plugin.schema.json` and bilingual `PLUGIN_DEVELOPMENT_GUIDE.md` with the
  full Schema, a POST extraction-code example, `{{password}}` variable
  injection and the script plugin protocol.
- The bundled sample plugin now downloads Rayload itself, resolving the latest
  release asset for the current ABI.

### Compliance and onboarding

- The first-run wizard now requires accepting the User Agreement and Privacy
  Policy before it can be completed.
- The About page and README carry a bilingual disclaimer.
- Settings are reorganized: Downloads, BitTorrent, ED2K and Network share one
  Downloader page, file categories have their own page, and navigation
  customization plus the floating-orb switch moved into the wizard with
  per-item descriptions.

### Fixed

- LAN settings and the LAN devices page now scroll correctly.
- Devices reachable on multiple ports are aggregated by fingerprint instead
  of appearing as duplicate entries.
- Long file names wrap correctly on the file-detail screen.
- All-devices statistics now include historical totals and trend charts.
- Headless CLI hosts now remove completed remote tasks instead of failing with
  "active download not found".
- Saving an empty password no longer clears the host account, cancelling a
  pairing cleans up both sides, and polling failures now surface an error.

### Security hardening

- Pairing now uses a one-time ticket and exchanges reverse public keys instead
  of transmitting the admin password; cancel and reject invalidate the ticket.
- LAN handoff is confined to the download root and records source IP, URL and
  task metadata in the audit log.
- Plugin requests obey the declared/granted permission intersection and
  `allowedDomains`; unsafe headers are stripped and ungranted cookies are never
  injected.

### Headless CLI

- Rebuilt `ray` / `rayload` as a terminal download console with YAML config,
  interactive `init`, daemon mode, systemd installation, tree status, task
  control, log tailing, plugin listing, device approval and `--json` output.
- Shorthand commands include `ray -s`, `ray -a`, `ray -c` and `ray -d`.
  `ray -s` and `ray -d list` print ANSI tree output (green online, red offline).
- `ray start` now detaches by default and writes `<data-dir>/rayload.log`;
  `ray log -f` follows it, `ray start --foreground` stays attached, and
  `ray start --restart` replaces a running instance. `ray install` registers
  the systemd service for boot startup.

### Builds and updates

- Separate `lite`, `full` and `fdroid` variants; LAN features ship only in
  `full`.
- Added an x86_64 release artifact that always uses the `full` feature set for
  x86 devices and emulators.
- Artifacts use the final names `Rayload-v1.0.4-lite-arm64.apk`,
  `Rayload-v1.0.4-full-arm64.apk`, `Rayload-v1.0.4-full-x86_64.apk`,
  `Rayload-v1.0.4-fdroid-arm64.apk` and
  `rayload-cli-v1.0.4-linux-x86_64.tar.gz`.
- The F-Droid variant uses the `com.shiwushuifeng.rayload.fdroid` application ID
  and its own launcher shortcuts, so it can be installed alongside the GitHub
  build.
- F-Droid builds ship no GitHub self-update path: the updater plugin is not
  loaded and update commands report that the F-Droid client owns upgrades.

### Build information

- Version: `1.0.4`
- Target API: 37 (Android 17)
- Minimum API: 24 (Android 7)
- Production ABIs: `arm64-v8a`, `x86_64` (full edition)
- Editions: Lite, Full, F-Droid and Linux CLI

---

# Rayload v1.0.3

## 中文

Rayload `v1.0.3` 是 Android 正式稳定版。本版本完成核心下载与任务管理、
系统交互与防错机制、数据看板与 UI 动效三轮开发，并补齐真机回归中发现的
细节问题。

### 下载与任务管理

- 新建任务支持一键粘贴、清空，多行链接自动拆分为多个独立任务。
- 高级防盗链新增 `Cookie`、`User-Agent`、`Referer`，安全拼装为 Aria2
  `header` 数组，特殊字符不会破坏解析。
- 长按任务卡片进入多选，支持全选、批量暂停/继续/彻底删除（二级确认）。
- 任务卡片支持左滑删除、右滑暂停，并调用 Android 原生马达提供轻微触觉反馈。
- 批量粘贴链接时预检重复任务，过滤列表内重复与已存在任务，并提示
  “已跳过 X 个重复任务”。
- 完善磁力链接与种子文件解析流程，文件选择列表与授权信息展示更稳定。
- 新增存储空间预警，空间不足时在建任务前给出明确提示。
- 文件校验支持 `MD5`、`SHA1`、`SHA256` 异步计算，界面显示
  “正在后台计算...”并提供复制按钮。

### 系统交互与防错

- 首次启动向导提供可跳过的多页引导、个性化与引擎选项、自动归档开关、
  全部分类图标和语言修改后的重启提醒，并修复底部安全区遮挡。
- 权限中心集中管理存储、通知、电池优化、未知应用安装与剪贴板权限，
  全部走 Android 原生权限申请。
- 通知设置迁入权限中心，新增下载开始/完成/失败提醒、通知中隐藏文件名、
  后台保活常驻通知；关闭保活后切换为原生极简静默通道，下载仍继续。
- 桌面长按图标提供“新建下载”静态快捷方式。
- App 内通过 GitHub Release 检查更新，支持仅检查正式版；关于页提供
  “立即检查”，网络或接口异常统一为中文提示。
- 自动归档支持自定义文件夹名称，例如将默认 `Video` 改为“影视”。
- 设置支持配置导出/导入 JSON，以及通过系统分享面板导出诊断日志。
- 局域网互联面板展示 Wi-Fi、热点或以太网私网 IPv4、RPC 6800、密钥与
  直连二维码，并排除虚拟网卡地址。

### 数据看板

- 主页顶部展示总下载大小、平均速率与当前会话下载量；平均速率只累计有
  下载活动的时间，按“本次会话已下载字节 ÷ 活动秒数”每 2 秒刷新。
- 数据统计页提供实时网速、总下载、总任务、当前会话下载四张核心卡片。
- 近 7 天下载趋势基于本地历史实时聚合；实时网速趋势每 2 秒采样、滚动
  保留 3 分钟，并显示平均值参考线与放大的坐标轴文字。
- 分类统计包含视频、音频、图片、文档、安装包、压缩包与其他。
- “全部”页标题旁小箭头可进入数据统计；统计页默认不占用底部导航栏。
- 当前会话数据通过 Aria2 RPC 获取，历史统计骨架已预留本地持久化。

### 界面与动效

- 下载速度、进度百分比使用平滑数字滚动动画。
- 多选模式顶部标题栏颜色与文字平滑渐变；左滑删除卡片带阻尼感弹性消失。
- 列表项、底部导航与按钮统一 Material 水波纹反馈。
- 任务列表、回收站、局域网互联补充极简 SVG 空状态插画与优化文案。
- 全站可点击热区不小于 44×44px，并修复暗色模式下文字与图标对比度问题。
- 设置底栏移除“…”菜单及“重启引擎”入口，只保留保存/放弃。
- 关于页版本号与平台合并展示；悬浮速度球更换初始位置，在统计页和设置页
  自动隐藏，并在外观设置中提供显示开关。
- 新建任务长表单保持紧凑，仅展开“高级选项”后滚动；认证信息输入框完整换行。
- 紧凑任务行只保留“任务详情”和“删除”，文件操作集中到详情页底部操作条；
  手机端文件页改为纵向卡片，桌面端表格不变。

### 构建信息

- 版本：`1.0.3`
- 目标 API：37（Android 17）
- 最低 API：24（Android 7）
- 生产架构：`arm64-v8a`
- 应用包名：`com.shiwushuifeng.rayload`

| 附件 | 文件大小 | SHA-256 |
| --- | --- | --- |
| `Rayload-v1.0.3-android17-arm64-release.apk` | 22,457,507 B | `d1604489b16602940461613fdcbf1d460b02d3cc55d2a201316a94b83878cab9` |
| `Rayload-v1.0.3-android17-arm64-debug.apk` | 120,378,194 B | `07b1faab074faafa4db998501e12b22d6213377518cca4156339b41d4b5fc115` |
| `Rayload-v1.0.3-x86_64-emulator.apk` | 22,385,829 B | `77daf51bd45a3570f31acf81f648c05dbe75a7df019bc9541249fc165c70dc31` |

- 校验文件：`SHA256SUMS-v1.0.3.txt`
- 验证：前端 1189 项测试、TypeScript、ESLint、Prettier、仓库完整性检查、
  Rust 通知/配置测试及 Android 模拟器冒烟测试全部通过。

Release 与 Debug APK 使用不同签名；切换安装前请先卸载另一版本。

## English

Rayload `v1.0.3` is the stable Android release that completes the download
engine and task-management work, system integration and guardrails, the
statistics dashboard, and the UI motion pass, together with fixes from device
regression testing.

### Downloads and tasks

- The new-task dialog adds one-tap paste and clear, and splits multi-line input
  into independent tasks.
- Advanced anti-leech fields `Cookie`, `User-Agent` and `Referer` are safely
  mapped to the Aria2 `header` array, including special characters.
- Long-press multi-select supports select-all plus batch pause, resume and
  permanent delete with a second confirmation.
- Task cards support swipe-to-delete and swipe-to-pause with native Android
  haptic feedback.
- Batch input filters duplicates before creating tasks and reports
  “Skipped X duplicate tasks”.
- Magnet and torrent parsing now handles file selection lists and
  authentication fields reliably.
- Disk-space checks warn before a download is likely to fail.
- File verification computes `MD5`, `SHA1` and `SHA256` asynchronously, shows a
  “calculating in background” notice, and offers copy actions.

### System integration and guardrails

- A skippable multi-page onboarding flow covers personalization, engine choice,
  auto-archive, all category icons and a restart reminder after language
  changes, with safe-area padding.
- The permission center manages storage, notifications, battery optimization,
  unknown-app installation and clipboard access through native Android prompts.
- Notification settings moved into the permission center and now include
  start/complete/error alerts, filename privacy and a background keep-alive
  notification with a native minimal silent channel.
- A static “New download” launcher shortcut is available on long-press.
- GitHub release checks support stable-only mode, with an About-page action and
  friendly Chinese network error messages.
- Auto-archive folder names are customizable.
- Configuration can be exported or imported as JSON, and diagnostic logs can be
  shared through the system share sheet.
- The LAN panel shows private Wi-Fi, hotspot or Ethernet IPv4, RPC port 6800,
  the secret and a direct-connect QR code while excluding virtual interfaces.

### Statistics dashboard

- The home overview shows total downloaded size, average speed and current
  session volume; average speed counts only active download time and refreshes
  every 2 seconds.
- The statistics page presents live speed, total download, total tasks and
  session download cards.
- The 7-day trend aggregates local history; the live speed trend samples every
  2 seconds over a rolling 3-minute window with an average reference line and
  larger axis labels.
- Category statistics cover video, audio, images, documents, packages, archives
  and other files.
- An arrow beside the “All” title opens statistics, which stays out of the
  bottom navigation by default.

### UI and motion

- Animated number rolling for speed and progress values.
- Smooth title-bar transition in multi-select mode and damped swipe-out cards.
- Material ripple feedback across lists, navigation and buttons.
- Minimal SVG empty states for tasks, trash and LAN devices.
- Minimum 44×44px touch targets and dark-mode contrast fixes.
- The settings footer no longer contains the overflow menu or engine restart.
- The About page combines version and platform badges; the floating speedometer
  has a new initial position, hides on statistics and settings pages, and can
  be disabled in Appearance settings.
- Long add-task forms stay compact and scroll only after Advanced options are
  expanded.
- Compact rows keep only task details and delete; file actions move to a fixed
  footer in the task detail page, and the mobile file tab uses stacked cards
  while the desktop table stays unchanged.

### Build information

- Version: `1.0.3`
- Target API: 37 (Android 17)
- Minimum API: 24 (Android 7)
- Production ABI: `arm64-v8a`
- Application ID: `com.shiwushuifeng.rayload`
- Artifacts: ARM64 release APK, ARM64 debug APK, x86_64 emulator APK and
  `SHA256SUMS-v1.0.3.txt`.
- Verification: 1189 frontend tests, TypeScript, ESLint, Prettier, repository
  integrity checks, Rust notification/config tests and Android emulator smoke
  tests passed.

Release and debug APKs use different signing identities; uninstall the other
variant before switching.

---

# Rayload v1.0.2

## 中文

Rayload `v1.0.2` 是 Android 正式版本，集中完成任务列表、悬浮速度球、
不息屏挂机、通知控制与设置体验的收尾修复。

### 任务列表与卡片

- 移除底部分页器，任务列表改为无缝无限滚动。
- 重排完整模式卡片：信息行与操作按钮行严格分离，不再重叠。
- 完整模式显示进度条；紧凑模式隐藏进度条，仅保留单行高度与百分比。
- 空状态增加“点击右下角 + 号新建任务，或从浏览器分享链接至 Rayload”引导。

### 悬浮速度球

- 单击弹出居中实时状态面板，悬浮球在面板打开时隐藏。
- 面板提供全部暂停、全部恢复、实时速度、任务数、网络状态与连接质量。
- 限速设置默认折叠；下载完成后关闭软件、重启引擎、应用按钮移出折叠区，常显。
- 支持贴边停靠为速度胶囊，修复恢复位置时超出屏幕被裁切的问题。
- 保留拖拽、吸附动画与主题色适配。

### 不息屏挂机

- 新增全屏挂机界面：主题色 Logo、呼吸光效、实时总下载速度与任务数。
- 挂机入口加入底部导航自定义，默认开启；外观跟随主题色与深浅模式。
- 挂机页右上角提供深浅外观切换；开启“减弱动态效果”时停用呼吸动画。
- 进入时申请原生屏幕常亮，退出时恢复默认。

### Android 原生与设置

- 常驻前台通知中文化，并补齐可用的暂停/继续控制按钮。
- 桌面图标回退为静态米金色图标，移除残缺的自适应图标配置。
- “下载完成后关闭软件”接入原生进程退出；“下载时保持唤醒”接入唤醒锁。
- 删除 Android 无法使用的“下载完成后运行程序”设置及其后端残留。
- 底部导航默认仅显示全部、挂机、设置、回收站与关于。
- 修复文本弹窗/Toast 遮挡顶部信息栏、设置页滚动条外露与输入框内透明带。
- BT 监听端口随机生成后立即回显并给出提示。

### 构建信息

- 版本：`1.0.2`
- 目标 API：37（Android 17）
- 最低 API：24（Android 7）
- 架构：`arm64-v8a`
- 附件：Release APK、Debug APK、`SHA256SUMS`
- Release SHA-256：`fc766310e10fbf2b6a996a15eede367cdb11404c1f9cc9b94c55fac8eb188db3`
- 验证：前端 1174 项测试通过；TypeScript、ESLint、Prettier 与仓库完整性检查通过。

## English

Rayload `v1.0.2` is the Android release that finishes the task list, floating
speedometer, keep-awake dashboard, notification controls, and settings polish.

### Task list and cards

- Removed the bottom pager; the task list now uses seamless infinite scroll.
- Reworked full-mode cards so metadata and action buttons occupy separate rows.
- Full mode shows a progress bar; compact mode keeps a single row with percent.
- Added clearer empty-state guidance for creating tasks or sharing links.

### Floating speedometer

- A centered live-status panel opens on tap while the capsule hides.
- Includes bulk pause/resume, live speeds, task counts, network status, and
  connection quality.
- Speed limits start collapsed; shutdown-when-complete, engine restart, and
  apply actions stay outside the collapsible section.
- Edge docking and position clamping prevent the expanded capsule from being
  clipped off-screen.

### Keep-awake mode

- Full-screen dashboard with a themed logo, breathing glow, live download speed,
  and active task count.
- Added to the customizable bottom navigation (enabled by default); follows the
  selected theme color and light/dark appearance.
- Built-in light/dark toggle; breathing animation respects reduced motion.
- Uses native screen-on while active and restores the default on exit.

### Android and settings

- Localized the persistent foreground notification and added working
  pause/resume actions.
- Restored a static gold launcher icon and removed the broken adaptive icon XML.
- Wired shutdown-when-complete to native process exit and keep-awake to a
  partial wake lock.
- Removed the unsupported desktop-only post-download program option.
- Bottom navigation now defaults to All, Keep Awake, Settings, Trash, and About.
- Fixed toast/dialog placement under the header, hidden scrollbars, and input
  fill gaps; randomized BT ports now report the generated value.

### Build

- Version: `1.0.2`
- Target API: 37 (Android 17)
- Minimum API: 24 (Android 7)
- ABI: `arm64-v8a`
- Assets: Release APK, Debug APK, `SHA256SUMS`
- Release SHA-256: `fc766310e10fbf2b6a996a15eede367cdb11404c1f9cc9b94c55fac8eb188db3`
- Verification: 1174 frontend tests passed; TypeScript, ESLint, Prettier, and
  repository integrity checks passed.

---

# Rayload v1.0.1-beta2

## 中文

Rayload `v1.0.1-beta2` 汇总了 beta1 的语言选择、品牌图标和 Android 原生修复，
并继续重构移动端任务体验、精简任务卡片、补上可恢复的文件回收站。

### 更新内容

#### Beta 2 移动端改进

- 移除任务卡片中已废弃的“打开文件位置”按钮。
- 移除任务卡片左侧的竖条拖拽把手，手机端改为长按任务卡片排序。
- 将“全部”“进行中”“失败”“已完成”等任务分类文字居中。
- 新增侧边栏“回收站”入口，可查看、恢复或彻底删除移入 `.trash` 的文件。
- 重构手机任务页顶部：只保留标题、排序和“更多操作”，全局操作收纳到底部动作面板。
- 将“新建任务”改为右下角悬浮按钮，减少拥挤和误触。
- 修复长任务名在卡片中竖排，以及手机页面标题被工具栏挤没的问题。

#### Beta 1 更新

- 修复首次启动语言下拉框无法展开的问题。
- 修复空任务页面 Logo 不显示的问题。
- 修复 Android 任务详情面板过窄和长路径挤压的问题。
- 修复文件分享误报“文件不存在”的问题，统一通过 FileProvider URI 分享。
- 修复权限引导在点击“稍后”后仍于冷启动重复出现的问题。
- 修复系统 SAF“使用此文件夹”回调未送达前端的问题。
- 全量更新 Android、Windows、macOS、iOS 和 Tauri 图标资源。
- 侧边栏、悬浮窗、关于页、空状态和加载状态统一使用全新的 35 度倾斜双向箭头 Logo。
- 首次启动时可直接选择界面语言，并在选择后立即应用。
- Release 介绍提供中英双语内容。
- GitHub README 顶部可通过语言选择器切换全部 27 种语言版本。

### 安装包

```text
Rayload-v1.0.2-android17-arm64-release.apk
```

- 目标：Android 17 / API 37
- 最低：Android 7.0 / API 24
- 架构：`arm64-v8a`
- SHA-256：`d23e60ad6039ea2bee5a5bf38899da5be85432ca3085af5948d0066c093f428c`

Release APK 使用 Rayload 独立签名。升级前请确认设备上安装的是同一签名版本。

## English

Rayload `v1.0.1-beta2` includes all beta 1 language, branding, and Android-native
fixes while continuing to rebuild the mobile task experience, simplify task
cards, and add a recoverable file Trash.

### What's new

#### Beta 2 mobile improvements

- Removed the obsolete open-location button from task cards.
- Removed the visible drag rail and enabled long-press reordering on phones.
- Centered task-scope navigation labels.
- Added a sidebar Trash panel for restoring or permanently deleting `.trash`
  entries.
- Rebuilt the mobile task header around the title, sort, and a bottom action
  sheet, and moved New Task to a floating action button.
- Fixed clipped mobile headings and vertically collapsed long task names.

#### Included from beta 1

- Fixed the first-launch language picker not opening.
- Fixed the missing empty-state logo.
- Expanded the Android task-detail drawer and fixed narrow path wrapping.
- Fixed false missing-file errors when sharing through the native share sheet.
- Persisted the permission-guide dismissal flag across cold starts.
- Moved SAF directory selection to the Android Activity Result API.
- Regenerated all Android, Windows, macOS, iOS, and Tauri icon assets.
- Applied the new 35-degree slanted double-arrow logo across the sidebar,
  floating window, About page, empty states, and loading presentation.
- Added language selection to first launch with immediate application.
- Added bilingual Chinese and English release notes.
- Added a GitHub language picker covering all 27 supported README editions.

### Package

```text
Rayload-v1.0.2-android17-arm64-release.apk
```

- Target: Android 17 / API 37
- Minimum: Android 7.0 / API 24
- ABI: `arm64-v8a`
- SHA-256: `d23e60ad6039ea2bee5a5bf38899da5be85432ca3085af5948d0066c093f428c`

The Release APK uses the independent Rayload signing identity. Verify that the
installed build uses the same signing certificate before upgrading.

Rayload is an independent, unofficial port based on Rayburst by AnInsomniacy and
follows the original MIT license.
