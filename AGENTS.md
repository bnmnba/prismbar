# AGENTS.md — OneRing 项目工作指南

> 面向 AI 协作者与人的工作约定。**详细设计不在本文件**，本文件只回答三件事：
> 现在到哪一步了、哪些边界不能碰、怎么算做完。
>
> 技术基线：`docs/OneRing V0.1 技术方案与开源拆解.md`
> 形态与技术再评估：`docs/ADR-001-入口形态从圆环改为贴边柱.md`（**先读这份，它解释了为什么下面全是"柱"而不是"环"**）
> 模块系统：`docs/ADR-002-模块系统与插件形态.md`
> 柱体三区交互与渲染：`docs/ADR-003-柱体三区交互与插件渲染契约.md`
> 产品路线与取舍：`readme.md`

---

## 0. 每个新会话的上手顺序

1. 读本文第 1 节（当前状态）→ 知道现在该干什么。
2. 读本文第 2 节（铁律）→ 知道不能干什么。
3. 需要细节再翻 `docs/` 的技术基线与 ADR-001，不要凭记忆写代码。

---

## 1. 当前状态

| 项 | 值 |
|---|---|
| 日期 | 2026-11-22 |
| 阶段 | **M0 已完成**：脚手架可跑、柱窗口按锚点定位、`cargo test` 8 项通过 |
| 产品定位 | 以**贴边竖柱**为入口、以 Rust 为时间权威来源、本地优先的时间管理工具（模块化） |
| 入口形态 | 贴屏幕边缘的柱状进度条，三区交互（**不是**悬浮圆环，见 ADR-001 / ADR-003） |
| 架构 | 模块是一等元素：内置模块（Vue）+ 外部模块（zip → iframe 沙箱），见 ADR-002 |
| 目标平台 | Windows 10 / 11 优先；macOS / Linux 不阻塞设计，但不在 V0.1 验收范围 |

本机环境（2026-11-22 实测）：Node v22.22.2 ✅ · pnpm 10.34.9 ✅ · git 2.55 ✅ · WebView2 157 ✅ · Rust 1.100.0 ✅ · MSVC（VS2022 Community + Win SDK）✅

**下一步**：M1 贴边柱（按 ADR-003 重写 `BarView` 的三区 + 三角端头，补拖动/吸附/不抢焦点）→ M1.5 模块壳（注册表 + 面板 + 装/删/排序 + 设置模块）→ M2 计时核心。

**已落地的代码事实**（别重复造）：
- `src-tauri/src/models/anchor.rs`：锚点 + 纯几何 `rect()`，8 项单测覆盖（含 DPI、夹取、防御性 scale）。
- `src-tauri/src/services/anchor_service.rs`：把锚点应用到窗口（先尺寸后位置）。
- `src-tauri/src/commands/{system,window}.rs`：`app_ping`、`window_get_anchor`、`window_set_anchor`。
- `src/views/BarView.vue` + `src/components/bar/BarRail.vue`：**M0 占位柱**（静态样本值，单区点击），待 ADR-003 重写。

---

## 2. 铁律（违反其一，代码就不该合并）

1. **Rust 是计时状态的唯一权威来源。** Vue/Pinia 只做展示与交互缓存，禁止把 Pinia 当计时真相。
2. **剩余时间永远由时间点算出**：`remaining = deadline_at - now`。禁止 `remaining--`、禁止用 `setInterval` 的 tick 次数代表经过时间。
3. **两种时钟各司其职**：落盘用 UTC Unix 秒（跨休眠、跨进程可恢复）；进程内测时间差用 `Instant`（单调时钟，防系统时间被改）。
4. **TimerScheduler 与 ReminderScheduler 互相独立。** 休息期间可由配置抑制独立护眼提醒，但两个调度器不得互相调用。
5. **事件只用于刷新 UI。** 任何事件丢失后，前端必须能靠一次 `getState` 恢复正确画面；所有事件处理必须幂等。
6. **阶段切换必须原子且落盘。** 一次切换只允许创建一条 Session，禁止重复 Session、重复提醒。
7. **V0.1 数据只落 SQLite**（`settings` / `timer_state` / `focus_sessions`）。Markdown 是长期模块（任务/笔记）的数据源原则，不要提前套到短生命周期计时状态上。
8. **本地优先是产品承诺**：不登录、不联网、无遥测、不引入云服务。
9. **不打断用户**：默认不锁屏、不强制休息，所有提醒可关闭、可延后。
10. **许可证红线**：Pausetta 是 GPL-3.0，禁止复制其代码，只能借鉴设计；DeepHUD / Pomotroid 为 MIT，也优先"读懂后重新实现"。
11. **不做逐像素点击穿透。** 柱窗口是"柱体 + 几像素留白"，整窗可点、不穿透、不做 `WM_NCHITTEST` 钩子、不轮询鼠标位置切换 `ignore_cursor_events`。**一旦代码里出现"检测鼠标是否在图形上再决定穿透"，说明形态又走回圆环了，停下来改设计。**
12. **窗口不抢焦点。** 点击柱体不得让前台应用失焦（在编辑器里打字的人点一下柱不该丢光标）。`focused(false)` + 必要时 `WS_EX_NOACTIVATE`。
13. **窗口位置用比例存，不用绝对像素。** 贴边窗口存 `edge + offset_ratio + monitor_id`；存 `(x, y)` 会在 125%/150% 缩放和换屏后漂移。
14. **目录即真相。** `plugins/<id>/module.json` 存在就算已安装；`modules.json`（将来是 SQLite）里的排序与开关只是缓存，缓存坏了必须能从磁盘重建，不允许出现"库里有、盘上没有"的双真相。
15. **模块只能通过 host API 用能力，不能扩展后端。** Tauri command 是编译期注册的，zip 不可能带来新的 Rust 能力。模块的一切需求都必须落在预先定义并校验过的 API 面上；想加能力 = 改宿主 = 升 `apiVersion`。
16. **柱体只允许一个"占柱模块"，且只能用声明式 BarSpec 渲染。** 禁止在柱窗口里嵌 iframe、禁止模块自带 HTML 进柱体、禁止两个模块同时画柱。

---

## 3. 技术栈（锁定；新增依赖须在本节登记理由）

| 层 | 选型 |
|---|---|
| 前端 | Vue 3 + TypeScript + Vite |
| 状态 | Pinia（仅 UI 状态） |
| 图形 | 纯 DOM + CSS（柱体是一个 `div`，不用 SVG、不用 Canvas、不引图表库） |
| 桌面 | Tauri 2 + 官方插件（notification / global-shortcut / autostart / store，按需引入） |
| 后端 | Rust stable-msvc |
| 异步 | tokio（仅在确有并发调度需求时引入） |
| 存储 | SQLite + rusqlite（启用 bundled，免装系统 SQLite） |
| 序列化 | serde / serde_json |
| 时间 | chrono（格式化与本地日期边界） |
| 日志 | tracing + tracing-subscriber |
| 测试 | Vitest（前端）+ cargo test（核心状态机） |
| 包管理 | pnpm（唯一，不混用 npm/yarn） |
| 模块解压 | `zip` crate（只做解压 + 校验；不引入需要 git 依赖的包） |
| 模块运行时 | iframe `sandbox` + Tauri `asset` 协议 + `postMessage` RPC（见 ADR-002 §2.8） |

版本策略：脚手架生成后提交并锁定 lockfile；Tauri 与插件保持同属 2.x；`HOST_API_VERSION` 是模块兼容性的唯一开关。

**为什么还是 Tauri**：柱形态让"透明 + 逐像素命中测试"降级为可选装饰；柱高动画只是 `transform: scaleY`；而路线图后半段全是 Web 强项。完整重算见 ADR-001 §5。

**为换栈留口**：`core/` 与 `services/` 不得依赖 Tauri API，将来换渲染层只替换 `infrastructure/` + `commands/`。

---

## 4. 目标目录结构

```text
.
├── AGENTS.md            # 本文件
├── readme.md            # 产品路线
├── docs/                # 设计与调研
│   ├── ADR-001-入口形态从圆环改为贴边柱.md
│   └── OneRing V0.1 技术方案与开源拆解.md
├── src/                 # Vue 前端
│   ├── modules/         # 模块宿主：注册表、内置模块定义、iframe RPC 桥
│   │   ├── registry.ts
│   │   ├── builtin/{timer,settings}/
│   │   └── host/{sandbox.ts,rpc.ts,barSpec.ts}
│   ├── components/{bar,module,settings,common}/
│   ├── composables/{useTimer,useBar,useWindow}.ts
│   ├── stores/{timer,settings,statistics}.ts
│   ├── services/{timerService,settingsService,statisticsService}.ts
│   ├── types/{timer,session,settings,module,bar}.ts
│   └── views/{BarView,PanelView,SettingsView}.vue
└── src-tauri/
    ├── src/
    │   ├── main.rs / lib.rs
    │   ├── commands/{timer,settings,window,statistics,module,bar}.rs
    │   ├── core/timer/{state,engine,transition,scheduler}.rs
    │   ├── core/reminder/{engine,scheduler}.rs
    │   ├── core/module/{manifest.rs,store.rs,install.rs}   # 纯 fs 逻辑，可单测
    │   ├── services/{timer,reminder,settings,statistics,anchor,module}_service.rs
    │   ├── models/{timer,session,settings,anchor,module,bar}.rs
    │   ├── repositories/{timer,session,settings}_repository.rs
    │   └── infrastructure/{database,notification,tray,shortcuts,displays}.rs
    ├── capabilities/
    └── tauri.conf.json
```

运行时目录（不进仓库，跟用户数据一起走）：

```text
{appDataDir}/OneRing/
├── .system/modules.json     # 排序 / 隐藏 / 占柱模块（缓存，可重建）
├── plugins/<id>/            # 已安装 = 这里有目录
└── packages/<id>.zip        # 仓库：可安装的包，也是卸载时的回收处
```

约束：`commands/` 只做参数校验与转发，业务逻辑一律下沉到 `services/`；`core/` 不依赖 Tauri API，保证可单测。

---

## 5. 计时契约

状态机：`status ∈ {idle, running, paused}` × `phase ∈ {focus, short_break, long_break}`。

```ts
interface TimerState {
  status: 'idle' | 'running' | 'paused'
  phase: 'focus' | 'short_break' | 'long_break'
  startedAt: number | null      // UTC 秒
  deadlineAt: number | null     // UTC 秒，running 时必填
  pausedAt: number | null
  remainingSeconds: number      // paused 时的权威值
  completedFocusRounds: number
  currentSessionId: string | null
}
```

计算规则：

| 场景 | 规则 |
|---|---|
| running | `remaining = max(0, deadlineAt - now)` |
| paused | `remaining = remainingSeconds`（不变） |
| 开始/继续 | `deadlineAt = now + duration`；继续时 `duration = remainingSeconds` |
| 暂停 | 先 `remainingSeconds = deadlineAt - now`，再置 paused |
| 结束 | 落一条 Session（记录 completed 真假）→ 清运行态 → 进下一阶段或 idle |
| 跳过休息 | 直接进 focus，不记完成轮次 |
| 轮次 | 仅**完整走完**的 focus 才 `completedFocusRounds += 1`；每满 `longBreakInterval` 进长休息 |

默认配置（秒为内部单位）：focus 1500 / short 300 / long 900 / 长休息间隔 4 / `autoStartFocus=false` / `autoStartBreak=true`。

**柱体只消费两个派生化**：`fill = remaining / total`（**柱高 ∝ 剩余**，随专注减少而变矮，见 ADR-001 §2）、`phase`（决定颜色）。端头形状已恒定（ADR-003），不再承载阶段。前端不得持有除这两个之外的计时真相。

---

## 6. Tauri 命令与事件契约

命令（统一返回最新 `TimerState`，前端据此整体刷新，不做乐观更新）：

```text
timer_get_state() / timer_start() / timer_pause() / timer_resume()
timer_stop() / timer_skip() / timer_reset()
timer_get_config() / timer_update_config(config)
settings_get(key) / settings_set(key, value)
statistics_today() / statistics_range(from, to)
window_get_anchor() / window_set_anchor(next) / window_cycle_edge()
window_show() / window_hide()

module_list() / module_install(zipPath) / module_remove(id) / module_refresh()
module_reorder(ids) / module_set_hidden(id, hidden)
bar_get_spec() / bar_set_spec(spec) / bar_clear() / bar_set_owner(id)
panel_toggle() / panel_close()
```

已实现：`app_ping`、`window_get_anchor`、`window_set_anchor`。其余按里程碑补齐，**不要提前留空壳命令**。

锚点结构（位置真相在 Rust，与 `timer_state` 一起落盘）：

```ts
interface WindowAnchor {
  edge: 'right' | 'left' | 'top' | 'bottom'
  offsetRatio: number        // 0..1，沿边位置，0.5 = 居中
  monitorId: string | null   // null = 主显示器
  thickness: number          // 可见厚度（逻辑像素）
  padIn: number              // 内侧留白（逻辑像素，0..8）
  padAlong: number           // 两端留白（逻辑像素，0..40）
  label: 'none' | 'minutes'  // 是否在柱体上显示剩余分钟
}
```

> `window_set_click_through(bool)` 是 M4 全屏休息遮罩才需要的命令，V0.1 不要实现。

事件（只做通知，不承载真相）：

```text
timer:state-changed  timer:tick  timer:phase-changed  timer:completed
reminder:triggered   reminder:dismissed
```

`timer:tick` 频率上限 1Hz，仅用于界面刷新；前端收到任何事件都必须能容忍丢失。

---

## 7. 数据库

位置：`{appDataDir}/OneRing/.system/onering.db`。迁移用 `PRAGMA user_version` 递增，只加列不删列，迁移失败要能回退到可用状态。

- `settings(key TEXT PK, value TEXT, updated_at INTEGER)`
- `timer_state(id INTEGER PK CHECK(id=1), state_json TEXT, updated_at INTEGER)`
- `focus_sessions(id TEXT PK, type TEXT, start_at INTEGER, end_at INTEGER, duration_seconds INTEGER, completed INTEGER, created_at INTEGER)`

窗口锚点存 `settings` 的 `window.anchor`（JSON）。统计口径：按**本地日期**切分（用 chrono 处理时区/跨午夜）；未完成 Session 不计入"完成番茄数"，但可计入"专注时长"（口径需在实现时写死并测试覆盖）。

---

## 8. 窗口（贴边柱）

### 8.1 几何

竖柱（`edge = right | left`），逻辑像素：

```text
窗口宽 W = thickness + padIn
窗口高 H = length + 2 * padAlong
柱体 = 贴屏幕物理边缘那一侧的 thickness 宽
贴右边缘：x = screenRight - W，柱体占 [screenRight - thickness, screenRight]
沿边位置：y = screenTop + clamp(offsetRatio * (screenH - H), 0, screenH - H)
横柱（top / bottom）把上面两轴对调
```

默认值：`thickness = 14`、`length = round(min(screenW, screenH) * 0.28)` 并 clamp 到 160–320、`padIn = 4`、`padAlong = 24`。

面积（1080p，`length = 302`）：窗口 18 × 350 ≈ 6.3k px²，其中 2.1k 是留白热区。原圆环为 25.6k px² 且 85% 不可见（测算见 ADR-001 §4.3）。

### 8.2 为什么这样定义热区

- 沿边两端各留 24px：**这段热区落在普通内容上，几乎不误伤任何控件**，是"点击区域大于可见区域"的主要来源。
- 内侧只留 4px：再多就会吃掉最大化窗口的垂直滚动条（Windows/Chrome 约 15px）。**这是已知取舍，不要为了手感调到 8px 以上**；想要更大目标请加长 `length`。
- 屏幕物理边缘给的是 Fitts 定律意义上的"无限深度"，所以**柱体越长越好用**，厚度不是主要目标。

### 8.3 窗口配置

- `transparent = true`（只为圆角与柱体两侧留白，不为穿透）
- `decorations = false`、`resizable = false`、`shadow = false`、`skipTaskbar = true`
- `alwaysOnTop = true`、`focused = false`；Windows 上验证是否还需 `WS_EX_NOACTIVATE`（用 `windows` crate 在 setup 里设）
- html/body 背景必须透明且首帧不闪白/黑

`panel`：独立窗口，可缩放、可隐藏，承载设置/统计。**不要通过改变柱窗口尺寸来"展开面板"** —— 悬停 resize 会抖，命中区域也跟着抖。

### 8.4 三区交互契约（ADR-003）

柱体沿边方向分三段，全部由宿主绘制：上三角（尖头朝下）→ 主柱体 → 下三角（尖头朝上）。

```text
capH  = max(8, round(thickness * 0.8))   // thickness 14 → 11
bodyH = length - 2 * capH                // 302 - 22 → 280
```

| 区域 | 语义 | 默认行为 |
|---|---|---|
| `capBottom`（下三角） | 次要操作 | 当前模块 `onSecondary`；计时模块 = 暂停/继续 |
| `capTop` + `body` | 主要操作 | 打开悬浮面板；可被模块 `onPrimary` 覆盖 |
| 右键 | 菜单 | 开始/暂停、跳过、结束、换边、设置、隐藏、退出 |
| 拖动 | 只允许沿边缘滑动，松手吸附最近边缘（可关） | — |
| 全局快捷键 | 显隐柱、开始/暂停（冲突要提示，不静默失败） | — |

**下三角热区必须向下延伸到 `padAlong`**（命中约 14×35 而非 14×11）；两处点击都走模块声明的回调，模块未声明时用上表默认值。

### 8.5 视觉契约

- 宿主骨架：轨道（全长低透明度底）+ 填充（阶段色）+ 上下三角端头。填充高 `= length * remaining / total`，自底边生长。
- 模块装饰层只能通过 **BarSpec** 声明（`edge-strip` 内侧细进度柱、`frame` 外围进度框等），宿主校验并绘制；**禁止模块自带 HTML 进柱体**。
- 阶段：focus = 暖橙 `#ff9f45`、短休 = 青绿 `#35d0b0`、长休 = 蓝紫 `#8b93ff`、paused = 降饱和 + 虚线断口（**不做闪烁**）。
- 冗余编码（色弱可读）：颜色 + `thickness ≥ 12` 时竖排显示剩余分钟数 + 下三角内 ⏸/▶ 图标。`label: 'none'` 是专家选项，默认不开。
- 未占柱（无 `bar.owner`）时：固定灰块 + 三角照画，点击回落到宿主默认。
- 动画只用 `transform: scaleY()`，1s `linear` 或每 tick 跳变；禁止对 `height` 做 transition（触发布局）。

### 8.6 必须实机验证（Windows）

8 项冒烟清单与逐项处置见 `ADR-001` §8，**任一项不通过不得进入 M2**。

回退顺序：先关透明（`transparent = false`，柱体即窗口、热区归零，零透明风险，只损失圆角）；仍不行再用 `SetWindowRgn` 裁形状（不透明、形状精确、热区失效）。

---

## 9. 编码约定

- 时长一律以**秒**为内部单位；对外展示再格式化。
- Rust 侧 `snake_case`，serde 输出统一 `camelCase`（`#[serde(rename_all = "camelCase")]`），TS 侧 `camelCase`。
- Tauri command 返回 `Result<T, String>`，错误文案面向用户可读；内部错误用 `thiserror` 分类型。
- 前端不实现业务状态机；composable 只做"状态 → 视图数据"的转换。
- 不引入 UI 组件库、动画库、图表库；样式用 CSS Variables 统一。
- 颜色不能单独承载状态，必须配合文字或形状（色弱可读）。
- 提交信息：`feat|fix|refactor|docs|chore: 一句话`；每个里程碑结束时仓库处于可运行状态。

---

## 10. 里程碑与验收（怎么算做完）

| 里程碑 | 内容 | 可执行的验收 |
|---|---|---|
| M0 初始化 | Vue+Vite+TS+Pinia、Tauri 2、pnpm 脚本、格式化 | `pnpm tauri dev` 出窗口；一个 echo command 前后端打通；能出 dev 构建 |
| M1 贴边柱 | 三区柱体（上下三角 + 主柱体）、BarSpec 渲染、沿边拖动、锚点持久化、不抢焦点 | 柱常驻屏幕边缘；拖到别处松手吸附回边；重启回到原位；150% 缩放不漂移；点柱编辑器不失焦；下三角热区够点 |
| M1.5 模块壳 | 模块注册表、悬浮面板、模块切换、装/删/排序、设置模块、iframe 沙箱与 RPC | 丢一个 zip 进 `plugins/` 重启即出现；UI 删除后 zip 回到 `packages/`；拖动能改顺序且重启保留；坏模块只让面板显示"加载失败"不影响壳 |
| M2 计时核心 | 状态机、六个操作、后台调度、持久化 | 隐藏窗口/销毁窗口后计时正确；杀进程重启能恢复；`cargo test` 覆盖状态机与恢复 |
| M3 番茄流程 | 自定义时长、自动切换、完成记录、声音提醒 | 连续跑完 4 轮，长休息正确触发；跳过休息进 focus；无重复 Session；柱高与剩余时间一致 |
| M4 护眼提醒 | 休息提醒、遮罩（此处才需要全屏透明窗口）、20-20-20、延后、空闲检测 | 专注结束触发一次且仅一次；休息中无冲突提醒；关闭后不再触发 |
| M5 托盘与快捷键 | 托盘菜单、显隐、开始/暂停、开机启动 | 隐藏后计时继续；快捷键不重复注册；退出时状态已落盘 |
| M6 统计 | 今日/本周时长、番茄数、历史列表 | 统计与 `focus_sessions` 完全一致；跨天口径经测试 |

开发顺序固定：`初始化 → 状态机 → 持久化 → 调度 → 贴边柱 → 窗口锚点 → 模块壳 → 提醒 → 托盘 → 统计 → 稳定性`。**不要先做 UI 再补计时。**
例外说明：按 ADR-002 §5，**M1.5 模块壳提到 M2 之前**（壳先立住，计时器以"模块"身份装入，避免为临时页面做改造）。

---

## 11. V0.1 明确不做

任务管理、日历、纪念日、知识库/双向链接、全局搜索、云同步、多设备、AI 助手、插件系统、团队协作、摄像头/视线检测、复杂知识图谱。

形态变更后新增三条：**不做鼠标位置轮询驱动的自动穿透、不做柱窗口悬停自动伸缩、不做多柱/多计时器同时显示。**

出现"顺手加一个小功能"的冲动时，先回到 `readme.md` 的版本路线与取舍。

---

## 12. 维护规则

- 改数据模型 → 同时改本文第 5、7 节与 `docs/` 架构文档。
- 改窗口形态或交互 → 同时改本文第 8 节与 ADR-001，并说明回退方案是否仍成立。
- 引入新依赖 → 在第 3 节登记一行理由；能用 CSS/标准库解决的不要加依赖。
- 每完成一个里程碑 → 更新第 1 节「当前状态」表格。

---

## 13. 模块系统（实现细则见 ADR-002）

### 13.1 一个模块是什么

- 已安装 = `plugins/<id>/module.json` 存在；`id` 同时是文件夹名与 zip 名，`^[a-z0-9][a-z0-9-]{1,63}$`。
- 内容是**已构建的静态资源**（`index.html` + js/css/图片），不要求、也不支持安装时构建。
- 外部模块跑在 iframe 沙箱里，与宿主不同源，只能通过 `postMessage` RPC 使用 host API。

### 13.2 安装的四条硬规则

1. **先解压到 `.tmp-<id>/`，校验通过后原子改名**——改名成功才算安装结束，不允许出现半装目录。
2. **逐条校验压缩包路径**：拒绝绝对路径、含 `..`、符号链接、设备文件；单文件 ≤ 32MB，总量 ≤ 128MB。
3. 校验 `id` 与 `module.json` 的 `id` 一致，`apiVersion ≤ HOST_API_VERSION`，`permissions` 只允许白名单子集（未知权限 = 拒绝安装，不静默忽略）。
4. 解压成功后 zip 移入 `packages/`；被拒绝的包移入 `packages/rejected/` 并写日志。

### 13.3 卸载的两条路径

| 触发 | 行为 |
|---|---|
| UI 卸载 | 若无 `packages/<id>.zip` 则先重打包 → 删目录 → 反注册 → 释放 `bar.owner` |
| 外部删目录 | 下次扫描发现目录消失 → 反注册（**不打包、不可恢复**，没有源可打） |

### 13.4 扫描时机

启动 / 面板打开 / UI 点刷新。**不装文件系统 watcher**（Windows 事件对目录删除不可靠，且这是低频操作）。

### 13.5 模块绝对不能做的事

任意文件读写、任意 HTTP、执行命令、注册新窗口/新快捷键、模块间直接通信、给柱体塞 HTML、依赖宿主内部组件或 Pinia store。

### 13.6 M1.5 只提供的 host API

`storage.get/set/remove`（自动 `mod:<id>:` 前缀）、`bar.setSpec/clear`、`panel.close/resize`、`host.version`、`log.*`。

新增 API = 改宿主 + 升 `HOST_API_VERSION`，且必须在 ADR-002 §2.7 的表格里登记。
