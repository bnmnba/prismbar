# OneRing V0.1 技术方案与开源拆解

> 版本：V2.0（2026-11-21 重写；上一版已废弃）
> 形态：贴屏幕边缘的柱状进度条 · 技术栈：Tauri 2 + Vue 3 + Rust + SQLite · 首发：Windows 10/11
> 相关文档：`docs/ADR-*.md`（按文件名找主题；本文件与 ADR 冲突时以 ADR 为准）、`TODO.md`（进度与待办）

---

## 1. 一句话

本地优先的 Windows 番茄钟护眼工具，入口是一条贴屏幕边缘的柱状进度条。**Rust 是时间的唯一权威，UI 只是显示器。**

## 2. 边界

### 2.1 V0.1 做

| 模块 | 内容 |
|---|---|
| 贴边柱 | 无边框、置顶、四边可切、沿边滑动、锚点记忆 |
| 计时 | 专注 / 短休 / 长休，开始、暂停、继续、结束、跳过、重置 |
| 提醒 | 阶段结束通知、声音、护眼提示、延后 |
| 托盘 | 显隐、开始/暂停、退出、tooltip 显示精确 `mm:ss` |
| 快捷键 | 显隐、开始/暂停 |
| 统计 | 今日专注时长、完成番茄数、历史列表 |
| 持久化 | 配置、锚点、计时状态、`focus_sessions` |

### 2.2 V0.1 不做

任务管理、日历、纪念日、Markdown 知识库、双向链接、全局搜索、云同步、多设备、AI 助手、插件、团队协作、摄像头/视线检测。

也不做：逐像素点击穿透、柱窗口悬停自动伸缩、多柱同时显示。

## 3. 界面与交互

### 3.1 常态：一根柱

```text
                                              screen edge
                                                     |
    ┌─── 窗口 18px（内侧 4px 热区）───┐              |
    │                            ▄▄▄▄│ ← 端头：平头 / 单凹 / 双凹 = 阶段
    │                            ██  │
    │                            ██  │ ← 进度柱：高度 ∝ 剩余比例
    │                            ██  │
    │                            ░░  │ ← 轨道：全长低透明度 + 每 5 分钟刻度
    │                            ░░  │
    └────────────────────────────────┘
              ↑ 两端各 24px 沿边热区
```

常态只表达四件事，不许再加：

| 信息 | 载体 |
|---|---|
| 已过比例 | 柱高（`scaleY = elapsed / total`，2026-11-22 修订，见 ADR-003 §2.3） |
| 阶段 | 柱色（颜色不单独承载状态；端头恒为三角热区，见 ADR-003） |
| 剩余分钟 | 柱体竖排数字，`thickness ≥ 12` 时显示 |
| 是否在跑 | 暂停时降饱和 + 虚线断口，**不闪烁** |

原圆环方案的"圆心显示当前时间"已删除：14px 宽的柱装不下时钟，它与番茄钟也无因果关系，看时间用托盘。

### 3.2 面板

独立窗口，浮在柱体旁侧，承载设置、统计、历史。**不通过放大柱窗口来展开** —— 悬停 resize 会抖，命中区域也不可预测。

```text
┌──────────────────────┐
│        18:32         │
│    [暂停] [结束]     │
├──────────────────────┤
│ 今日专注 1小时25分钟  │
│ 已完成番茄 3 / 8     │
├──────────────────────┤
│ 设置       统计       │
└──────────────────────┘
```

### 3.3 交互

| 操作 | 行为 |
|---|---|
| 单击柱体 | 开始 / 暂停 |
| 右键柱体 | 菜单：开始暂停、跳过、结束、换边、设置、隐藏、退出 |
| 拖动 | 只沿边缘滑动，松手吸附最近边缘 |
| 全局快捷键 | 显隐柱、开始/暂停 |

柱窗口**不抢前台焦点**：在编辑器里打字时点一下柱，光标不能丢。

### 3.4 视觉

| 阶段 | 颜色 | 端头 |
|---|---|---|
| focus | 主题强调色 | 平头 |
| short_break | 青绿 | 单内凹 |
| long_break | 蓝紫 | 双内凹 |
| paused | 上述色降饱和 | 虚线断口 |

颜色 + 形状 + 文字三重编码，色弱可用。

## 4. 技术选型

| 层 | 选型 | 理由 |
|---|---|---|
| 前端 | Vue 3 + TS + Vite | 路线图后半段全是表单/列表/编辑器/图表 |
| 图形 | 纯 DOM + CSS | 一根柱用不着 SVG 或 Canvas |
| 状态 | Pinia | 只存 UI 状态 |
| 桌面 | Tauri 2 | WebView2 是系统组件，包体小 |
| 后台 | Rust | 计时权威、跨休眠恢复、单测友好 |
| 异步 | tokio | 调度器需要 |
| 存储 | SQLite + rusqlite(bundled) | 免装系统 SQLite |
| 时间 | chrono | 本地日期边界 |
| 日志 | tracing | —— |
| 测试 | Vitest + cargo test | 状态机必须可测 |

### 4.1 为什么还是 Tauri

1. **形态变更消掉了它最大的坑。** 圆环要求逐像素点击穿透，WebView2 做不到；柱的留白本身就是热区，不需要穿透。
2. **动画不再是短板。** 柱高变化 = 一个 `div` 的 `transform: scaleY`，走 GPU 合成层。
3. **Rust 本来就是刚需。** 计时权威、tokio 调度、rusqlite 都要用 Rust 写，Tauri 是顺带得到的 UI 层。

加权对比（410 vs WPF 390，只差 4%）与翻盘条件见 ADR-001 §5 —— 那是个接近的决定，胜负手是"长期路线适配"。因此额外设一条约束：**`core/` 与 `services/` 不得依赖 Tauri API**，将来换渲染层只需替换 `infrastructure/` 与 `commands/`。

### 4.2 柱的实现

不用 SVG、不用 Canvas、不用动画库。柱体是 `div`，进度是 `transform`。

```html
<div class="bar" :data-phase="phase" :class="{ 'is-paused': paused }">
  <div class="bar__track"></div>                                  <!-- 静态刻度 -->
  <div class="bar__fill" :style="{ '--fill-ratio': fillRatio }"></div>
  <div class="bar__cap"></div>                                    <!-- 端头形状 -->
  <div class="bar__label">{{ minutes }}</div>                     <!-- 不参与缩放 -->
</div>
```

```css
.bar__fill {
  position: absolute; inset: 0;
  transform-origin: bottom center;
  transform: scaleY(var(--fill-ratio));
  transition: transform 1s linear;
  background: var(--phase-color);
  will-change: transform;
}
```

四个必须知道的细节：

1. **标签必须与柱体分层。** 放进被 `scaleY` 的元素里，数字会被纵向拉扁。
2. **柱体层不能有描边和圆角。** 缩放会把边框一起拉伸；圆角只做在容器上，靠 `overflow: hidden` 裁切。
3. **`transition` 只是视觉平滑。** 事件丢了下一帧仍然正确，动画会自己追上 —— 这就是"事件只用于刷新 UI"。
4. `thickness < 12` 时隐藏标签，只靠柱与刻度读数。

### 4.3 依赖纪律

P0：Vue / TS / Pinia / Tauri / Rust / serde / SQLite。P1：tokio / chrono / tracing / Vitest。

不引 UI 组件库、动画库、图表库。能用 CSS 与标准库解决的，不为了省几行代码加依赖。

## 5. 计时契约

### 5.1 状态

```rust
enum TimerStatus { Idle, Running, Paused }
enum TimerPhase  { Focus, ShortBreak, LongBreak }

struct TimerState {
    status, phase,
    started_at:  Option<i64>,   // UTC 秒
    deadline_at: Option<i64>,   // UTC 秒，Running 时必填
    paused_at:   Option<i64>,
    remaining_seconds: i64,     // Paused 时的权威值
    completed_focus_rounds: u32,
    current_session_id: Option<String>,
}
```

### 5.2 计算规则

| 场景 | 规则 |
|---|---|
| running | `remaining = max(0, deadline_at - now)` |
| paused | `remaining = remaining_seconds` |
| 开始 / 继续 | `deadline_at = now + duration`（继续时 duration 取 remaining） |
| 暂停 | 先 `remaining_seconds = deadline_at - now`，再置 Paused |
| 结束 | 落一条 Session → 清运行态 → 下一阶段或 Idle |
| 跳过休息 | 直接进 Focus，不记轮次 |
| 轮次 | 仅完整走完的 Focus 才 `+1`；每满 `longBreakInterval` 进长休 |

**禁止** `remaining--`、禁止用 tick 次数代表经过时间。两种时钟各司其职：

- 落盘用 **UTC Unix 秒**（跨休眠、跨进程可恢复）。
- 进程内测时间差用 **`Instant`**（单调时钟，防系统时间被改）。

### 5.3 默认配置

| 项 | 值 |
|---|---|
| focus / short / long | 1500 / 300 / 900 秒 |
| 长休间隔 | 4 |
| 自动开始专注 / 休息 | false / true |

内部单位一律秒，展示时再格式化。

### 5.4 状态约束

1. Running 必须有有效 `deadline_at`。
2. Paused 必须有 `remaining_seconds`。
3. Idle 不允许存在运行中的 Session。
4. 阶段切换必须原子且落盘，**一次切换只创建一条 Session**。
5. 前端不实现状态机。

## 6. 命令与事件

### 6.1 命令

```text
timer_get_state / timer_start / timer_pause / timer_resume
timer_stop / timer_skip / timer_reset
timer_get_config / timer_update_config
settings_get / settings_set
statistics_today / statistics_range
window_get_anchor / window_set_anchor / window_cycle_edge
window_show / window_hide
```

统一返回最新 `TimerState`，前端整体刷新，**不做乐观更新**。`commands/` 只校验参数与转发，业务在 `services/`。返回 `Result<T, String>`，错误文案面向用户可读。

`window_set_click_through` 是 M4 全屏遮罩才需要的，V0.1 不实现。

### 6.2 锚点

```ts
interface WindowAnchor {
  edge: 'right' | 'left' | 'top' | 'bottom'
  offsetRatio: number       // 0..1，沿边位置
  monitorId: string | null  // null = 主显示器
  thickness: number         // 逻辑像素
  padIn: number             // 内侧留白 0..8
  padAlong: number          // 两端留白 0..40
  label: 'none' | 'minutes'
}
```

由 Rust 算出实际窗口矩形并 `set_position/set_size`，前端不做几何运算，位置不存绝对坐标。

### 6.3 事件

```text
timer:state-changed  timer:tick  timer:phase-changed  timer:completed
reminder:triggered   reminder:dismissed
```

`timer:tick` 上限 1Hz，只做刷新。**任何事件丢失后，前端必须能靠一次 `getState` 恢复正确画面**；所有处理必须幂等。

## 7. 存储

位置：`{appDataDir}/OneRing/.system/onering.db`。迁移用 `PRAGMA user_version` 递增，只加列不删列，失败要能回退到可用状态。配置统一走 `settings` 表，**不引入额外配置文件**，避免两套真相。

```sql
CREATE TABLE settings (
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL,
    updated_at INTEGER NOT NULL
);

CREATE TABLE timer_state (
    id INTEGER PRIMARY KEY CHECK (id = 1),
    state_json TEXT NOT NULL,
    updated_at INTEGER NOT NULL
);

CREATE TABLE focus_sessions (
    id TEXT PRIMARY KEY,
    type TEXT NOT NULL,
    start_at INTEGER NOT NULL,
    end_at INTEGER NOT NULL,
    duration_seconds INTEGER NOT NULL,
    completed INTEGER NOT NULL DEFAULT 0,
    created_at INTEGER NOT NULL
);
```

锚点存 `settings` 的 `window.anchor`（JSON）。

**统计口径**（实现时写死并测试覆盖）：按**本地日期**切分（chrono 处理时区与跨午夜）；未完成 Session 不计入"完成番茄数"，但计入"专注时长"。

## 8. 窗口

### 8.1 几何

```text
W = thickness + padIn
H = length + 2 * padAlong
贴右：x = screenRight - W，柱体占 [screenRight - thickness, screenRight]
沿边：y = screenTop + clamp(offsetRatio * (screenH - H), 0, screenH - H)
```

默认 `thickness 14 / padIn 4 / padAlong 24 / length = clamp(0.28 × min(w,h), 160, 320)`。横柱对调两轴。

`length` 用屏幕比例，保证 4K 上够显眼、小屏上不占半屏；`offsetRatio` 用比例，保证换缩放后不漂移。

### 8.2 配置

```json
{ "label": "bar", "width": 18, "height": 350,
  "transparent": true, "decorations": false, "alwaysOnTop": true,
  "resizable": false, "focus": false, "skipTaskbar": true, "shadow": false }
```

- `transparent` **只**为 4px 圆角与两侧留白，不为穿透。
- 整窗可点，不调 `set_ignore_cursor_events`，不做 `WM_NCHITTEST`。
- 不抢焦点：`focus = false`；不行再上 `WS_EX_NOACTIVATE`（`windows` crate，setup 阶段）。

### 8.3 多显示器与 DPI

存 `monitorId` + `offsetRatio`，不存绝对坐标。显示器消失（拔线、投影切换）→ 回落主屏并重新 clamp。厚度与留白用逻辑像素，位置用比例。

### 8.4 必须实机验证

透明首帧无黑底/白闪；100/125/150/175% 不漂移；换屏与热插拔；置顶 vs 最大化/全屏独占/Win11 Snap；点击不抢焦点；录屏是否黑块。

**回退 A（首选）**：`transparent = false`，柱体即窗口、热区归零 —— 零透明风险，只损失圆角。
**回退 B**：`SetWindowRgn` 裁剪形状，不透明、形状精确、热区失效。

## 9. 架构与目录

```text
Vue 3（BarView / PanelView / SettingsView，Pinia 只存 UI 状态）
        │ Tauri Commands / Events
Rust（TimerService · ReminderService · AnchorService · SettingsService · StatisticsService
      TimerScheduler · ReminderScheduler · Repositories）
        │
SQLite（settings / timer_state / focus_sessions）
```

```text
src/
├── components/{bar,timer,settings,common}/
├── composables/{useTimer,useBar,useWindow}.ts
├── stores/{timer,settings,statistics}.ts
├── services/{timer,settings,statistics}Service.ts
├── types/{timer,session,settings}.ts
└── views/{BarView,PanelView,SettingsView}.vue

src-tauri/src/
├── commands/{timer,settings,window,statistics}.rs
├── core/timer/{state,engine,transition,scheduler}.rs
├── core/reminder/{engine,scheduler}.rs
├── services/{timer,reminder,settings,statistics,anchor}_service.rs
├── models/{timer,session,settings,anchor}.rs
├── repositories/{timer,session,settings}_repository.rs
└── infrastructure/{database,notification,tray,shortcuts,displays}.rs
```

分层：`commands/` 校验转发 → `services/` 编排 → `core/` 纯逻辑（不依赖 Tauri，可单测）→ `repositories/` 持久化。**`core/` 里出现 `tauri::` 就是违规。**

**两个调度器互不依赖**：TimerScheduler 管番茄阶段，ReminderScheduler 管独立护眼提醒。休息期间可抑制独立提醒，但两者不得互相调用。

## 10. 故障恢复

启动时：初始化 SQLite → 读 `timer_state` → 读 `window.anchor` → 取当前时间 → 按 `deadline_at` 算剩余 → 判断是否已跨过结束点 → 执行恢复策略 → 恢复托盘 → 按锚点重建柱窗口。

- 正常退出：落盘后停止后台计时。
- 异常退出：按上次落盘状态 + 恢复策略处理。
- **系统休眠 ≠ 应用崩溃**，两者分开处理；休眠唤醒后一律按时间点重算。

## 11. 里程碑

| 里程碑 | 内容 | 验收 |
|---|---|---|
| M0 初始化 | Vue+Vite+TS+Pinia、Tauri 2、pnpm、格式化 | `pnpm tauri dev` 出窗口；echo command 打通；能出 dev 构建 |
| M1 贴边柱 | 透明置顶窗口、柱体、锚点、吸附、不抢焦点 | 常驻边缘；拖走松手吸附回边；重启复原；150% 不漂移；点柱不丢焦点 |
| M2 计时核心 | 状态机、六个操作、后台调度、持久化 | 隐藏/销毁窗口计时正确；杀进程重启可恢复；`cargo test` 覆盖状态机与恢复 |
| M3 番茄流程 | 自定义时长、自动切换、记录、声音 | 四轮长休正确；跳过休息进 focus；无重复 Session；柱高与剩余一致 |
| M4 护眼提醒 | 提醒、遮罩、20-20-20、延后、空闲检测 | 专注结束触发一次且仅一次；休息中无冲突提醒；关闭后不触发 |
| M5 托盘与快捷键 | 托盘菜单、显隐、开始暂停、开机启动 | 隐藏后计时继续；快捷键不重复注册；退出已落盘 |
| M6 统计 | 今日/本周、番茄数、历史 | 与 `focus_sessions` 完全一致；跨天口径经测试 |

顺序固定：`初始化 → 状态机 → 持久化 → 调度 → 贴边柱 → 锚点 → 提醒 → 托盘 → 统计 → 稳定性`。**不要先做 UI 再补计时。**

## 12. 测试清单

**计时**：开始/暂停/继续/结束/跳过/重置；连续四轮；改时长；关窗恢复；退出重启；系统休眠；跨午夜；系统时间被改；事件重复；数据库异常。

**窗口**：置顶；贴边无缝隙；四边切换；沿边拖动与吸附；锚点持久化；透明首帧；整窗可点；不抢焦点；面板独立；多显示器与热插拔；分辨率变化；100/125/150/175%；全屏应用；滚动条遮挡可接受性；录屏；回退 A 可用。

**护眼**：专注结束提醒；短/长休提醒；休息结束提醒；延后；跳过；禁用；系统空闲；睡眠；通知权限关闭。

## 13. 风险

| 风险 | 处置 |
|---|---|
| 计时漂移 | 时间戳 + 单调时钟 |
| 窗口隐藏导致停止 | Rust 后台计时 |
| 休眠导致阶段错误 | 唤醒后按时间点重算 |
| 事件重复触发 | 幂等设计 |
| 透明窗口异常 | 回退 A（不透明） |
| 柱体遮挡滚动条 | `padIn` ≤ 4px + 可换边 |
| 柱窗口抢焦点 | `focus=false` + `WS_EX_NOACTIVATE` |
| 高 DPI 下漂移 | 存比例 + 逻辑像素 |
| 多显示器热插拔 | 存 `monitorId`，失效回落 |
| 悬停展开抖动 | 面板独立成窗 |
| 快捷键冲突 | 注册失败即提示 |
| 通知被系统屏蔽 | 应用内提醒兜底 |

## 14. 开源项目拆解

四个项目都只**借鉴设计与接口**，代码重新实现。

| 项目 | 栈 | 许可 | 借鉴 | 不借鉴 |
|---|---|---|---|---|
| DeepHUD | Tauri + React | MIT | HUD 窗口配置、完整计时器分层、SQLite 记录 | React 页面 |
| Pausetta | Tauri 2 + Vue 3 | **GPL-3.0** | Rust 后台调度器、`next_trigger_at` 模式、空闲检测、提醒延后 | 任何代码（GPL 传染） |
| LockIn | 未核实 | 需核对 | 悬浮窗口尺寸策略、拖动定位、托盘 | **圆环与鼠标穿透**（已不需要） |
| Pomotroid | Tauri 2 + Svelte | MIT | 计时线程、`Instant`、固定 tick + 漂移修正、休眠唤醒 | Svelte 前端 |

最有价值的单个设计（Pausetta）：每个提醒类别存 `next_trigger_at` 而不是递减计数。

```rust
if now >= schedule.next_trigger_at { trigger_reminder(); }
```

阅读顺序：DeepHUD（完整架构）→ Pausetta（后台提醒与 Vue 通信）→ Pomotroid（可靠状态机）→ LockIn（悬浮交互）。

**复用红线**：Pausetta 是 GPL-3.0，复制代码会传染整个项目；MIT 项目也优先"读懂后重写"。正式复用前核对仓库 LICENSE、依赖许可证与素材许可，不要只看 README。

## 15. 参考资料

- Tauri 2：https://v2.tauri.app/ ｜ 架构：https://tauri.app/concept/architecture/
- Vue 3：https://vuejs.org/ ｜ Pinia：https://pinia.vuejs.org/
- Rust：https://www.rust-lang.org/ ｜ Tokio：https://tokio.rs/
- SQLite：https://www.sqlite.org/docs.html
- DeepHUD：https://github.com/hktjayaranga/deephud
- Pausetta：https://github.com/MasihTak/Pausetta
- LockIn：https://github.com/shymonke/lockin
- Pomotroid：https://github.com/Splode/pomotroid

编码前应再核对各仓库最新代码、依赖版本与许可证。
