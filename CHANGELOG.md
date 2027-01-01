# Changelog

All notable changes to Jump1 are recorded here. Each published version is also
available on the [GitHub Releases page](https://github.com/JCLee777/jump1/releases).

## [Unreleased]

### 简体中文

### English

## [0.1.45] - 2027-01-01

### 简体中文

- 修复 macOS 测试环境下剪贴板端到端测试因读取系统剪贴板变更计数而偶发失败的问题，确保发布构建全量测试稳定通过。

### English

- Fixed clipboard end-to-end tests on macOS failing due to reading the host pasteboard change count during test seeding, ensuring reliable release test runs.

## [0.1.44] - 2027-01-01

### 简体中文

- 新增应用内轻量剪贴板历史浮层：在 Jump1 任意输入框（主页搜索、JSON/YAML/Markdown 编辑器、翻译、编解码、设置等）按 `⌘V` / `Ctrl+V` 时原地弹出紧凑浮动卡片，支持输入筛选、上下循环选择与回车插入当前光标处；连按两次 `⌘V` / `Ctrl+V` 可直接插入最新一条历史记录，按 `Esc` 或点击空白处关闭并恢复原焦点。

### English

- Added an in-app compact clipboard history popover: pressing `⌘V` / `Ctrl+V` inside any Jump1 input (launcher search, JSON/YAML/Markdown editors, Translate, Codec, Settings, etc.) opens a floating card over the current view with live search, wrap-around selection, and inline insertion at the cursor; pressing `⌘V` / `Ctrl+V` twice quickly inserts the most recent item, and pressing `Esc` or clicking the backdrop restores focus.

## [0.1.43] - 2027-01-01

### 简体中文

- 新增本地二维码识别能力：主页剪贴板建议会自动异步识别剪贴板图片及单个图片文件中的二维码，直接预览识别结果并提供打开链接与复制内容操作；剪贴板历史中的图片条目也可通过 `⌘K` / `Ctrl+K` 菜单一键识别并复制二维码内容。
- 优化列表键盘导航：主页、剪贴板与操作菜单的上下方向键支持首尾循环跳转；修复主页存在「最近使用」网格时小屏下按方向键选中项未滚入可视区域的问题。

### English

- Added local QR code decoding: home clipboard suggestions now asynchronously scan clipboard images and single image files for QR codes, previewing the decoded payload inline with one-key open-link and copy actions; image entries in clipboard history can also be scanned via the `⌘K` / `Ctrl+K` action menu.
- Improved list keyboard navigation: up/down arrow keys now wrap around at the top and bottom in the launcher, clipboard, and action menu; fixed an issue where selecting items on compact screens with Recent Applications visible failed to scroll the active item into view.

## [0.1.42] - 2026-12-18

### 简体中文

- 移除 Git 工作区、仓库搜索及项目的 Git 状态、分支、提交、工作树、Stash 和远程仓库操作；保留文件、文件夹、项目搜索及项目管理功能。
- 升级 GPUI Kit 至 `0.12.0`（GPUI 0.3.15 / GPUI Component 0.12.0），并将 Rust 工具链升级至 `1.100.1`，同时适配新版 HTTP 客户端结果类型与统一的 `IntoElement` 实现。

### English

- Removed the Git workspace, repository search, and project Git status, branch, commit, worktree, stash, and remote-repository actions. File, folder, project search, and project management remain.
- Upgraded GPUI Kit to `0.12.0` (GPUI 0.3.15 / GPUI Component 0.12.0) and the Rust toolchain to `1.100.1`, adapting to the updated HTTP client result type and blanket `IntoElement` implementation.

## [0.1.41] - 2026-12-18

### 简体中文

- 修复更新下载完成后，若更新就绪提示随主面板失焦隐藏，全局快捷键会被该提示状态拦住而无法再次唤出面板的问题：主快捷键始终可切换面板，快捷绑定在面板隐藏时也会先唤回面板和更新提示。

### English

- Fixed an issue where, after an update finished downloading, hiding the panel with the update-ready prompt still open caused global shortcuts to be ignored, making the panel unreachable: the launcher shortcut now always toggles the panel, and shortcut bindings first restore a hidden panel with its update prompt.

## [0.1.40] - 2026-12-18

### 简体中文

- 修复 macOS 在终端密码提示等启用 Secure Event Input 的场景下呼出启动器时面板无法获得键盘焦点的问题：检测安全输入状态并临时使用非激活面板成为 key window，不再尝试抢占应用激活。

### English

- Fixed an issue on macOS where invoking the launcher during a terminal password prompt or other Secure Event Input session left the panel without keyboard focus: detect secure input and temporarily present the panel as a non-activating key window instead of trying to steal app activation.

## [0.1.39] - 2026-12-18

### 简体中文

- 修复 macOS 呼出主面板时窗口偶尔未成为活动窗口或键盘焦点未落到当前输入控件的问题：显示面板时显式激活应用与窗口，并在激活后恢复插件输入框或操作菜单焦点。

### English

- Fixed an issue on macOS where a shown launcher panel could occasionally remain inactive or leave keyboard focus off the current input: explicitly activate the app and window when showing the panel and restore focus to the active plugin input or action menu after activation.

## [0.1.38] - 2026-12-18

### 简体中文

- 修复 macOS 下光标聚焦在其他应用输入框时，通过全局快捷键唤出剪切板等面板出现闪一下即消失的问题：主面板改用常规激活式浮层 `NSPanel`（`WindowKind::Floating`）避免非激活面板与输入法争抢焦点，在面板呼出瞬间屏蔽瞬时失焦误隐藏，并在执行快捷绑定时立即记录来源应用以稳定回贴。

### English

- Fixed an issue on macOS where triggering a global shortcut (such as opening Clipboard) while focused in another app's text field caused the panel to flash briefly and disappear: switched the main launcher to an activating floating `NSPanel` (`WindowKind::Floating`) to avoid focus contention with active text inputs/IMEs, guarded against transient resign-key events right after showing the panel, and recorded the previous frontmost app when running shortcut bindings.

## [0.1.37] - 2026-12-18

### 简体中文

- 将 Git 工作区拆分为独立原生窗口，脱离启动器面板：主面板隐藏、失焦或切换应用时不会隐藏 Git 窗口，可同时打开多个仓库窗口，同仓库再次打开会复用已有窗口；关闭有提交说明或审核中的窗口前会先确认。
- 输入 `git` 打开仓库工作区，查看提交历史与逐行差异，按文件暂存或取消暂存，审核后创建本地提交。
- 项目操作菜单新增 Git 变更、分支、提交、工作树和储藏搜索，可定位文件、复制分支名和完整哈希。
- 主页根据剪贴板内容推荐操作，可在设置中关闭。修复识别部分中文文本时可能崩溃的问题。
- 新增 `f` 文件、`d` 文件夹和 `p` 开发项目搜索，支持指定目录、复制路径和用 VS Code 打开。
- 在主页和剪贴板按 ⌘K 或 Ctrl+K 搜索操作。项目支持选择默认编辑器、在终端打开、收藏、最近使用和查看本地 Git 状态。

### English

- Moved the Git workspace into its own native window, independent of the launcher panel: hiding or blurring the launcher no longer hides Git, each repository can have its own window, reopening reuses the existing window, and closing with a draft commit message or an open review asks for confirmation.
- Type `git` to browse repositories, inspect commit history and diffs, stage or unstage files, and review a local commit before confirming it.
- Browse Git changes, branches, commits, worktrees and stashes from project actions. Reveal changed files and copy branch names or full hashes.
- Added optional clipboard suggestions on Home and fixed a crash when detecting some Unicode text.
- Search files (`f`), folders (`d`) and projects (`p`), scope searches to a directory, copy paths or open results in VS Code.
- Press ⌘K or Ctrl+K to search actions on Home and in Clipboard. Choose a project editor, open a terminal, favorite projects and see recent projects and local Git status.

## [0.1.36] - 2026-12-18

### 简体中文

- 修复 macOS 下在终端、浏览器、全屏应用与多桌面空间等场景中按快捷键无法弹出面板的问题：启动时保持 `Accessory` 激活策略避免被框架重置为普通应用，将主启动器窗口切换为非激活式浮层面板（`NSPanel` / `WindowKind::PopUp`），并配置浮层层级、`CanJoinAllSpaces | FullScreenAuxiliary`、禁止失活自动隐藏及模态窗口可用性，确保跨空间、全屏及弹窗场景下都能稳定呼出。

### English

- Fixed an issue on macOS where pressing the global shortcut failed to show the launcher over Terminal, browsers, full-screen apps, and other Mission Control spaces: preserved the `Accessory` activation policy at startup, switched the main launcher window to a non-activating floating `NSPanel` (`WindowKind::PopUp`), and configured popup window level, `CanJoinAllSpaces | FullScreenAuxiliary`, `hidesOnDeactivate = false`, and `worksWhenModal = true` for reliable activation everywhere.

## [0.1.35] - 2026-12-03

### 简体中文

- 修复 macOS 下偶发按主快捷键无法呼出面板的问题：改用原生窗口可见性（`isVisible`）联合判断显隐避免状态脱节误隐藏，并补齐 macOS 端 `show_panel_window`（`orderFrontRegardless` + `makeKeyAndOrderFront`）确保全屏应用与跨桌面空间下稳定弹出。

### English

- Fixed an intermittent issue on macOS where pressing the launcher hotkey failed to show the panel: checked native window visibility (`isVisible`) alongside active state to prevent accidental hide toggles, and implemented macOS `show_panel_window` using `orderFrontRegardless` + `makeKeyAndOrderFront` for reliable activation across full-screen spaces.

## [0.1.34] - 2026-12-03

### 简体中文

- 修复升级后旧版剪切板历史 `data.bin` 中存在 16–32 MB 大图条目时导致后续历史被截断的问题：将捕获上限恢复为 32 MB，并将历史解码上限独立提升至 64 MB。

### English

- Fixed legacy clipboard `data.bin` truncation when upgrading past historical 16–32 MB image entries by restoring the 32 MB capture limit and raising the decoder limit to 64 MB.

## [0.1.33] - 2026-12-03

### 简体中文

- 修复剪贴板轮询导致内存持续飙升的问题：先做零分配的 `NSPasteboard.changeCount` 变更比对，未变化时不再重复读取系统剪贴板内容。
- 重构剪贴板图片存储与内存管理：未压缩 TIFF 截图自动无损转为 PNG，图片字节独立落盘至 `plugins/clipboard/blobs/` 按需读取（自动迁移并瘦身旧版 `data.bin`，过期条目自动清理无引用图片），移除图片与纯文本条目的冗余原生剪贴板副本，并在切换或关闭预览时即时回收 GPU 纹理。
- 全局快捷键改为阻塞事件驱动监听，消除待机时每秒 20 次轮询唤醒并降低呼出延迟；为 macOS 剪贴板、前台应用检测及图标读取补充 `autoreleasepool`。
- 内置工具页面（JSON、YAML、Markdown、翻译、编解码及自定义搜索设置面板）改为首次打开时懒加载，显著降低冷启动耗时与日常常驻内存。

### English

- Fixed high memory growth during background clipboard polling by checking `NSPasteboard.changeCount` before reading clipboard contents.
- Reworked clipboard image storage and memory lifecycle: lossless PNG compression for uncompressed TIFF screenshots, on-disk blob storage (`plugins/clipboard/blobs/`) with lazy reads and automatic migration/garbage collection, removal of redundant native pasteboard payloads on images and plain text, and immediate GPU texture eviction when switching or closing previews.
- Switched global hotkeys from 50ms polling to blocking event-driven listening (zero idle wakeups, lower trigger latency) and wrapped macOS Objective-C pasteboard, frontmost-app, and icon calls in `autoreleasepool`.
- Lazy-initialized built-in tool pages (JSON, YAML, Markdown, Translate, Codec, and Web Search settings) on first open to speed up cold start and cut baseline memory usage.

## [0.1.32] - 2026-12-03

### 简体中文

- 新增「编解码与哈希（Codec）」工具插件：支持 Base64 编解码、URL 编解码、JWT 解析（含 Header/Payload 格式化与过期状态提示）以及 MD5 / SHA-256 实时计算，并支持从剪切板一键导入自动识别。
- 启动器新增即时结果工具（数学表达式计算、Unix 时间戳互转 / `now`、UUID v4 生成）以及自定义前缀快捷网页搜索（内置 `gh`、`mdn`、`npm`、`cargo`、`java`、`python`、`pypi`、`bd`，可在设置页增删管理）。
- 增强本地路径识别与快速定位：支持 `~`、引号包裹、`file://` URL、转义空格与 `:行号:列号` 路径，在启动器与剪切板预览中均可一键在 Finder / 文件管理器中打开定位。
- 剪切板新增快捷动作：支持一键发送文本到 JSON / YAML / Markdown / 编解码 / 翻译插件，并支持 `Shift+Enter` 纯文本粘贴。
- 修复 macOS 部分系统应用搜不到（补充扫描 `Finder.app` 与 `/System/Library/CoreServices/Applications`）、图书等应用图标空白（增加 `NSWorkspace` 图标兜底）以及中文长文本单行省略号截断异常的问题。

### English

- Added the **Codec & Hash** tool plugin with live Base64 encode/decode, URL encode/decode, JWT inspection (formatted Header/Payload and expiration status), and MD5 / SHA-256 hashing, including smart auto-detection when opened from Clipboard.
- Added instant Launcher tools (math calculator, Unix timestamp converter / `now`, UUID v4 generator) and custom prefix-triggered web search (`gh`, `mdn`, `npm`, `cargo`, `java`, `python`, `pypi`, `bd`, customizable in Settings).
- Enhanced local path recognition and quick Reveal in Finder / File Manager from both Launcher and Clipboard preview, supporting `~`, quoted paths, `file://` URLs, shell-escaped spaces, and `:line:col` suffixes.
- Added Clipboard quick actions to send items directly to JSON, YAML, Markdown, Codec, or Translate, plus `Shift+Enter` plain-text paste.
- Fixed missing macOS CoreServices system apps (added `Finder.app` and `/System/Library/CoreServices/Applications`), fixed blank macOS app icons such as Books via `NSWorkspace` fallback, and fixed CJK single-line ellipsis truncation.

## [0.1.31] - 2026-12-02

### 简体中文

- 修复深色模式下侧边栏与内容区明暗割裂、卡片与输入框边界不清晰的问题，优化深色画布、卡片与凹陷输入框层级。
- 工具栏纯图标按钮新增悬停提示（Tooltip）；JSON 与 YAML 对比模式新增差异计数显示（如 `1 / 3`）；剪切板顶栏新增预览开关按钮。
- 修复长结果列表滚动时单项行高被压缩不一致的问题，并将列表行高调整为更舒适的 50px。
- 修复 YAML / JSON 编辑器为空时点击格式化出现 `null` 或报错的问题；清理设置页快捷键列表底部的多余分割线并统一自定义尺寸输入框背景。

### English

- Fixed dark mode contrast and layering across the sidebar, grouped cards, and recessed input frames.
- Added macOS-style hover tooltips to toolbar icon buttons, added a difference counter (e.g. `1 / 3`) in JSON/YAML compare mode, and added a preview toggle button in the Clipboard header.
- Fixed list rows shrinking unevenly when search results overflow, and adjusted row height to a more comfortable 50px.
- Fixed formatting empty YAML/JSON editors inserting `null` or reporting an error; removed the trailing divider on the last shortcut row and aligned panel size number inputs.

## [0.1.30] - 2026-12-02

### 简体中文

- 全面重构应用 UI 为 macOS 原生风格：建立共享组件层（`src/ui/`），统一顶栏、底栏物理键帽、原生按钮、分段切换、自定义胶囊开关与弹窗，采用 Apple System Colors 并修复选中态与按钮反色对比度。
- 重构全部内置页面：主页采用 Spotlight 风格大号无框搜索与干净列表；剪切板收拢为融合搜索顶栏与无缝预览分栏；JSON、YAML 与 Markdown 编辑器改为无缝铺满工作台；翻译页升级为对称双栏卡片；设置页采用 macOS 系统设置侧边栏与分组卡片，并移除冗余的灰色默认强调色选项。
- 统一重构应用内多色图标体系：优化内置 SVG 视觉比例与线宽，在主页、剪切板和设置侧边栏统一使用彩色圆角图标徽章。
- 修复新安装或卸载应用后列表不自动刷新的问题：通过系统原生文件系统事件（macOS `kqueue`、Windows `FindFirstChangeNotificationW`）监听应用目录变更，防抖后后台自动更新应用列表。

### English

- Redesigned the entire UI in native macOS style: introduced shared UI primitives (`src/ui/`) with unified headers, physical keycap hints, native push buttons, segmented controls, custom pill switches, and modals, adopting Apple System Colors with proper inverted selection contrast.
- Rebuilt all built-in pages: Spotlight-style frameless search and clean rows for Launcher, unified search header and split preview for Clipboard, seamless full-bleed workbenches for JSON, YAML, and Markdown editors, symmetric two-pane cards for Translate, and a macOS System Settings layout for Settings while removing the redundant gray default accent swatch.
- Unified the built-in multicolor icon system: refined SVG proportions and stroke weights, and applied consistent colored rounded icon badges across Launcher, Clipboard, and Settings.
- Fixed installed or removed applications not refreshing automatically: added native OS directory watchers (macOS `kqueue`, Windows `FindFirstChangeNotificationW`) with debounced background rescans.

## [0.1.29] - 2026-11-05

### 简体中文

- macOS 窗口支持原生毛玻璃背景，并为启动器、设置页和固定剪贴板窗口统一半透明配色。
- 统一启动器、设置页和插件输入框的背景，消除灰色外框与白色内底的分层；优化翻译设置页的玻璃卡片。
- 修复 UI Kit 根节点不透明底色遮挡窗口模糊效果的问题。

### English

- Added native macOS frosted backgrounds and shared translucent styling across the launcher, settings, and pinned clipboard windows.
- Unified input backgrounds across the launcher, settings, and plugins, removing the gray frame and white inner layer; refined the translation settings glass panel.
- Fixed the UI kit root background obscuring the native window blur.

## [0.1.28] - 2026-10-29

### 简体中文

- 剪切板文本预览改为只读语法高亮编辑器，支持全文选中复制且不再限制显示长度，并改善大段文本的渲染流畅度。
- 修复剪切板预览的键盘导航、关闭和关闭后的焦点恢复问题。
- 固定图片预览窗口按源图比例调整尺寸，拖动缩放时保持比例。
- 统一应用滚动条颜色并提高可见性。

### English

- Replaced clipboard text previews with a read-only syntax-highlighted editor, enabling full selection and copying without a display length limit while improving responsiveness for long text.
- Fixed clipboard preview keyboard navigation, closing, and focus restoration.
- Sized pinned image previews to the source image's aspect ratio and preserved it while resizing.
- Made scrollbar colors consistent across the app and improved their visibility.

## [0.1.26] - 2026-10-19

### 简体中文

- 修复更新就绪弹窗中的更新说明无法自动换行、右侧内容被裁切的问题。

### English

- Fixed update notes being clipped instead of wrapping in the update-ready dialog.

## [0.1.25] - 2026-10-19

### 简体中文

- 改进 Windows 应用检索，加入开始菜单应用并获取更清晰的应用图标，支持启动 AppsFolder 应用。
- 修复 Windows 固定剪贴板便笺缺少标题栏控件的问题。

### English

- Improved Windows app discovery by indexing Start menu apps, resolving clearer app icons, and launching AppsFolder apps.
- Restored title bar controls for pinned clipboard notes on Windows.

## [0.1.24] - 2026-10-19

### 简体中文

- 新增 Markdown 编辑器插件，支持语法高亮、实时预览、剪切板导入和本地草稿恢复。
- Markdown 预览支持显示网络图片、本地绝对路径、`file://` 和 `data:` URL 图片。
- Markdown 分栏视图中，编辑器和预览的滚动位置保持同步。
- 优化 Markdown 预览滚动，使用虚拟列表减少分栏模式下的渲染开销。
- 增加仅开发构建可用的帧耗时统计浮层，便于排查界面性能问题。

### English

- Added a Markdown editor plugin with syntax highlighting, live preview, clipboard import, and local draft recovery.
- Markdown previews now display network images, as well as images referenced by absolute local paths, `file://` URLs, and `data:` URLs.
- Synchronized scrolling between the editor and preview in split view.
- Optimized Markdown preview scrolling with virtualized rendering to reduce work in split view.
- Added a frame timing overlay for development builds to help diagnose UI performance issues.

## [0.1.23] - 2026-10-19

### 简体中文

- 新增 macOS Intel（x86_64）安装包，并支持应用内检查和安装匹配当前架构的更新。

### English

- Added an Intel (x86_64) macOS package and in-app updates matching the current architecture.

## [0.1.21] - 2026-10-19

### 简体中文

- 更新就绪弹窗打开时自动获取焦点，并阻止鼠标和悬停操作触达后台界面。

### English

- Move focus into the update-ready dialog and block mouse and hover interactions with the background while it is open.

## [0.1.20] - 2026-10-19

### 简体中文

- 剪切板历史支持收藏和收藏筛选；清空历史时保留收藏内容。
- 在剪切板页面按 Ctrl+D，可将选中内容打开为主题色背景的置顶便签。
- 首页文件夹和插件快捷入口支持按使用次数排序，默认按使用次数排序。

### English

- Added clipboard favorites and a favorites filter; clearing history keeps favorites.
- Press Ctrl+D in the clipboard page to open the selected item in an always-on-top note with an accent-tinted background.
- Home folder and plugin shortcuts can be sorted by usage, with usage-based sorting as the default.

## [0.1.19] - 2026-10-16

### 简体中文

- 统一内置图标的线条粗细、画布尺寸和视觉风格。

### English

- Unified the stroke weight, canvas size, and visual style of built-in icons.

## [0.1.18] - 2026-10-16

### 简体中文

- 更新就绪弹窗显示版本号和对应语言的更新日志，支持滚动查看。
- 弹窗打开期间拦截后台界面操作和全局快捷键；按 Esc 可关闭提示。

### English

- Show the version and localized release notes in the update-ready dialog, with scrolling for long notes.
- Block background interactions and global shortcuts while the dialog is open; press Escape to dismiss it.

## [0.1.17] - 2026-10-16

### 简体中文

- 汉化剪切板历史中的类型标签和图片名称。
- 剪切板预览支持打开网页链接，并为 JSON、YAML 和常见代码格式添加语法高亮。
- 主页设置中的显示和隐藏选项改为开关。

### English

- Localized clipboard history type labels and image titles.
- Added browser opening for clipboard links and syntax highlighting for JSON, YAML, and common code formats.
- Changed the home page visibility settings to switches.

## [0.1.16] - 2026-10-16

### 简体中文

- 应用启动后自动检查更新，并每 12 小时轮询一次；发现新版本后在后台下载，完成后提示安装并重启。

### English

- Check for updates after startup and every 12 hours. Download new releases in the background and prompt to install and relaunch when ready.

## [0.1.15] - 2026-10-16

### 简体中文

- 修复 macOS 剪切板图片预览倒置的问题。

### English

- Fixed upside-down clipboard image previews on macOS.

## [0.1.14] - 2026-10-14

### 简体中文

- Windows 搜索现包含控制面板、任务管理器、设置和常用系统管理工具，并支持中文、英文及拼音搜索。

### English

- Windows search now includes Control Panel, Task Manager, Settings, and common system tools, with Chinese, English, and pinyin search support.

## [0.1.13] - 2026-10-13

### 简体中文

- 修复 Windows 托盘图标左右键事件识别；面板已显示时再次点击不改变窗口状态。
- 为 Windows 可执行文件嵌入应用图标，增加便携 ZIP 打包，并在 GitHub Release 中构建 Windows 版本。
- 增加 Windows 用户级安装程序，创建开始菜单入口并支持卸载；卸载时清除登录启动项，GitHub Release 同时提供安装程序和便携 ZIP。
- Windows 设置页支持检查、下载和经用户确认后安装更新。
- Windows 启动时使用系统互斥锁保证单例；“登录时启动”会在登录后于后台启动并注册全局快捷键。

### English

- Fixed Windows notification area click handling; clicking again while the panel is visible leaves it unchanged.
- Embedded the app icon in the Windows executable, added portable ZIP packaging, and added Windows builds to GitHub Releases.
- Added a per-user Windows installer with a Start Menu shortcut and uninstaller that removes the login startup entry; GitHub Releases now provide both the installer and portable ZIP.
- Added Windows update checks, downloads, and installation after explicit user confirmation.
- Enforced a single running Windows instance and implemented “Run at login” to start in the background with global shortcuts ready.

## [0.1.12] - 2026-10-12

### 简体中文

- 主页新增文稿文件夹快捷入口，并将个人、下载、文稿入口名称简化。
- 设置 → 主页可分别控制内置插件和文件夹快捷操作是否显示在主页默认列表中。
- 强调色选择改为仅显示色块，移除颜色文字提示。

### English

- Added a Documents folder shortcut to the home page and shortened the Home, Downloads, and Documents labels.
- Added separate settings to show or hide built-in plugins and folder actions in the home page's default list.
- Simplified accent color selection to swatches without text labels.

## [0.1.11] - 2026-10-12

### 简体中文

- 修复多显示器下启动器仍显示在默认屏幕的问题；面板启动或快捷键唤起时，会在鼠标所在屏幕居中显示。

### English

- Fixed the launcher appearing on the default display in multi-display setups. The panel now opens centered on the display containing the pointer at startup and when invoked by its hotkey.

## [0.1.10] - 2026-10-12

### 简体中文

- 修复深色主题下灰色强调色的翻译按钮文字对比度，调整设置页“保存并测试”和翻译页“翻译”按钮的文字颜色。

### English

- Improved text contrast for translation buttons with the gray accent in dark mode, including “Save and test” in settings and “Translate” on the translation page.

## [0.1.9] - 2026-10-12

### 简体中文

- 修复 macOS 系统应用名称索引，支持使用中文名称、拼音全拼和首字母搜索活动监视器等应用。
- macOS 会读取应用包中的编译本地化名称，搜索框也明确提示支持中文和拼音。

### English

- Fixed localized name indexing for macOS system apps, enabling searches by Chinese name, full pinyin, and initials.
- Read compiled localized names from app bundles and clarified Chinese and pinyin support in the launcher search hint.

## [0.1.8] - 2026-10-11

### 简体中文

- 打开翻译插件时自动填入剪切板文本，并移除手动读取剪切板按钮。
- 修复译文内容撑宽输入区的问题，原文和译文输入框现在保持等宽。

### English

- Automatically fills the translation page with clipboard text when opened and removes the manual clipboard button.
- Prevented translated content from expanding its field, keeping the source and translation inputs the same width.

## [0.1.7] - 2026-10-11

### 简体中文

- 新增大模型翻译插件，支持中英文自动翻译方向、剪贴板导入和复制译文。
- 支持配置 OpenAI、DeepSeek 和自定义兼容接口，并可在设置中保存和测试连接。
- 优化翻译页面布局，原文和译文输入区对齐并随面板高度伸展，翻译操作位于两栏中间。

### English

- Added an AI translation plugin with automatic Chinese and English direction, clipboard import, and copyable results.
- Added OpenAI, DeepSeek, and custom compatible endpoint settings, with API key saving and connection testing.
- Refined the translation layout with aligned, resizable source and result fields and a centered translate action.

## [0.1.6] - 2026-10-10

### 简体中文

- 优化剪贴板图片预览速度与缓存管理，离开剪贴板页面后释放图片缓存。
- 调整设置页布局与主题对比度。

### English

- Improved clipboard image preview speed and cache management, releasing image caches when leaving the clipboard page.
- Refined settings layout and theme contrast.

## [0.1.5] - 2026-10-10

### 简体中文

- 简化软件更新页面，聚焦当前版本、更新状态和新版本说明。
- 移除冗余介绍、安装提示和历史版本列表。

### English

- Simplified the software update page to focus on the current version, update status, and new release notes.
- Removed redundant descriptions, installation hints, and release history.

## [0.1.4] - 2026-10-10

### 简体中文

- 软件更新支持在应用内下载；确认安装后自动替换应用并重新启动。

### English

- Software updates can now be downloaded in the app, then installed after confirmation with an automatic relaunch.

## [0.1.3] - 2026-10-10

### 简体中文

- 启动器首页支持使用左右方向键切换选中项目。

### English

- The launcher home screen now supports moving the selection with the left and right arrow keys.

## [0.1.2] - 2026-10-10

### 简体中文

- GitHub API 限流或不可用时，自动回退到公开 Releases feed 检查更新。

### English

- Update checks now fall back to the public Releases feed when the GitHub API is rate-limited or unavailable.

## [0.1.0] - 2026-10-10

### 简体中文

- Jump1 首个公开版本，提供轻量桌面启动器与工具箱。
- 支持应用搜索、剪切板历史、JSON 和 YAML 编辑器、快捷方式与设置。
- 提供 Apple Silicon macOS 安装包，以及基于 GitHub 的更新检查、更新日志和版本记录。

### English

- Initial public release of Jump1, a lightweight desktop launcher and utility toolkit.
- Application search, clipboard history, JSON and YAML editors, shortcuts, and settings.
- Apple Silicon macOS package and GitHub-based update checks, release notes, and version history.

## [0.1.1] - 2026-10-10

### 简体中文

- 更新日志提供简体中文和英文，并在应用内按当前界面语言显示。
- 发布流程会检查中英文说明均已填写。

### English

- Release notes are available in Simplified Chinese and English, and the app displays the matching language.
- The release workflow verifies that both translations are present.
