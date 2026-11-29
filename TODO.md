# TODO.md

> 唯一的待办与进度清单。做完的删掉，不留"已完成"堆积。
> 规则在 `AGENTS.md`，名词在 `docs/GLOSSARY-术语表.md`，验收标准在 `docs/ADR-008-里程碑与验收标准.md`。

## 一、当前状态

| 项 | 值 |
|---|---|
| 阶段 | **M2 计时状态机已跑通**（七个命令 + 1Hz 调度 + 运行页真数据 + 柱体接真实进度）；遮屏（M4 的护眼提醒）已落地，**每块屏一个窗口**（见 Y）；**面板六页：番茄钟 / 待办 / 计时 / 计算器 / 工具箱 / 我的（ADR-013 / ADR-014 / ADR-015）**；剩下 SQLite 三表与 Session 记录 |
| 仓库 | GitHub `https://github.com/bnmnba/prismbar.git`（`origin/master`）；2026-11-28 首次推送 149 个跟踪文件 |
| 环境 | node v24.13.0 · pnpm 10.28.2（均在 `D:\app\node-v24.13.0-win-x64`） · Rust 1.100 stable-msvc · WebView2 157 |
| 校验 | `pnpm check`、`cargo test`（**143 passed**）、零编译告警均通过；**中英双语已落地（§AJ）**，英文排版放不下已修（§AK：面板 420、卡片等高）；工具箱（取色 + 截屏 + 录屏占位）已落代码并实机自测（见 N）；柱体启动链路与面板首击已实机自测（见 O），exe 已按 `pnpm tauri build --no-bundle` 重建；实机探针脚本收进 `scripts/`（见 P）；窗口池（见 AD）已落代码；**柱体改为原生窗口（见 AE）已落代码，四边几何 / 三角 / 拖动已实机验过；剩启动耗时、悬停、任务管理器进程数与 CPU 未测** |
| 未验 | M2 状态机的实机链路（右键暂停/继续、到点自动切阶段、运行页每秒刷新、重启后接着走、**暂停中杀进程再启动仍停在暂停且剩余不变**）；番茄钟四个输入框的实机手感（夹取回填、空框还原、回车提交、句子里的内联框对齐）；兜底宽度调到 0 后那条柱消失、且应用设置仍能从「我的」进；设置页三项步进的实机手感；开机启动（只有 release 可用）；置顶重申（要另一个 TOPMOST 窗口压上来才触发；压完之后放着不管，0.5 秒内应自己回到上面；开始菜单/通知中心展开时柱体没被兜底顶到其上方，若被顶上去就在 `is_covered` 里排除 shell 弹层）；150% + uiScale 1.8 时面板停在屏幕内；改缩放后柱窗口矩形跟着变；`×` 与 Esc 收起；**本轮三处（跑着改番茄钟时长后「已过」照常上涨、暂停再继续后总长不变；点最外那条柱回到上次那一页、点内容柱才切模块；正计时填上柱上限后能上柱、到上限柱体满格转红）**；**计算器页（键盘直接敲、`=` 之后按字符开新算式、`1/3` 的 `≈` 与 20 位说明、40 位以上结果在结果行里滚动而不是顶走按键、缩放下键位手感）** |
| 运行方式 | `pnpm tauri dev`（会自己起 Vite）。**不要**只跑 `pnpm run dev`——那只起前端，没有桌面外壳 |
| 直接打开 | `pnpm tauri build --no-bundle` → `src-tauri/target/release/prismbar.exe`（单文件，双击即开）。**只有这条命令会内嵌前端**：`cargo build --release` 打出来的 exe 缺 `custom-protocol`，会去加载 `localhost:1420`（见 O）。冷启动到柱窗可见的旧实测是 266 / 286 ms（那时柱窗还是 WebView2，之后复测到 5–8 秒，其中 4–6 秒是建窗本身）；**柱体改成原生窗后（AE）这条账不再成立，等实机复测**。首次启动在 **exe 旁边**生成 `prismbar.json`（便携态，ADR-016）：拷 exe + 这个文件到别的机器就是整套配置 |

## 一之二、本轮交接（新会话先读这段）

**2026-11-28 晚 · 文档轮（范围定稿，未动代码）**：SQLite / 统计 / 托盘 / V0.2+ 路线全部砍掉（见 `docs/暂不实现.md`）；ADR-007 改为「`prismbar.json` 唯一存档 + 临时文件原子替换」，**原子替换写入尚未落代码**（进定稿门，ADR-008 §2 第 2 条）；ADR-008 删 M1.5 / M5 / M6，版本号定为 **v0.1.0-beta.1**；AGENTS 铁律 §四.7 与 §五索引、ADR-005 §1、ADR-009、readme（路线 / 原则 / 下载节）均已联动改。「阶段」行里"剩下 SQLite 三表与 Session 记录"已过时，持久化收尾以 ADR-008 §2 为准。

**最新一轮是 §AK（英文排版放不下：面板加宽 + 卡片几何）**：双绿、尚未提交，待实机验。**§AJ（中英双语，ADR-020）**：双绿、尚未提交，待实机验。**§AI（快捷键并入框选 + 快捷键可改可取消 + 面板重开不切页）**双绿、尚未提交，待实机验。**§AH（贴图「保存」走系统另存为对话框，ADR-019 修订）**用户尚未实机验；**§AG（贴图批注，ADR-019）**用户已实机验过批注绘制（回执截图四类形状都在用）；**§AE（柱体改为原生窗口，ADR-018）**四边几何与拖动已实机验过，余项见 AE 末尾；更早的 A / B 只作背景读。

更早那轮两件事，均双绿、**尚未提交**：

**A. 应用设置模块**

- **兜底柱改成应用设置的柱**：模块 id `prefs`，`edge-guard` 这个名字不再存在。它 `bar.renders:true` + `bar.pin:"last"` + `tab:false` + `runPage:null`，宿主不认识这个 id（ADR-002 §2.5）。
- **两个柱宽分开**：`bar.tickWidth`（2–6，全局）与 `bar.guardWidth`（**0–12**，按「屏幕 × 边」各存）。默认都是 2，但改一个不动另一个（ADR-003 §2.4.2）。兜底宽度可以是 0 = 这条边不要兜底柱：那条柱在 `clampColumns` 里被滤掉（不是"0 像素宽的柱"），应用设置改从「我的」进；柱体厚度不会因此变 0（至少留一条占位柱）。
- **缩放可写**：`ui_set_scale` 写盘后会重设柱窗矩形、重摆面板并广播。面板的 `--vpx` 用 `max(scale, 1)`，不跟着缩小（ADR-011 §2.7）。
- **开机启动**：`app_get_autostart` / `app_set_autostart` 直写 `HKCU\…\Run`，没有引入新依赖。**开发构建下 `available: false`**，设置页的开关禁用并说明。
- **置顶重申**：`window_service::keep_topmost` 起一条线程，前台事件是快路径，`MsgWaitForMultipleObjectsEx` 的 1 秒超时做兜底；两条路径共用 `is_covered`，只在"真被压住"时把柱窗挪回 TOPMOST 带顶（ADR-003 §2.6）。
- **「我的」行尾 `›`**：只有有设置页的模块才有；没有设置页的行 `disabled`。
- 面板尺寸夹到工作区 90%，缩放拉到 3.0 也不会比屏幕高。
- **修掉「× 点了没反应」**：标题栏的 `@pointerdown` 会在按钮上冒泡触发 `startDragging()`，
  Windows 上它是同步 `SendMessageW(WM_NCLBUTTONDOWN)`，阻塞 WebView2 UI 线程到拖动结束，
  `mouseup` 收不到 → `click` 判不成点击。现在 `dragPanel` 遇到 `button` 直接返回（不是给每个按钮加 `.stop`，
  将来标题栏再添按钮不必靠记性），`×` 另加 `@pointerdown.stop` 兜一层。
  顺手把 `@click="closePanel"` 换成带 `try/catch` 的 `close()`：之前 invoke 失败是 unhandled rejection，日志里什么都看不到。

**B. M2 配置块（番茄钟的可改值）**

- **`timer.config` 整份一个键**存在 `prismbar.json`（ADR-004 §4）。M2 建库时原样搬进 `settings` 表，键名不变。
- **七个键**：三段时长（秒存、分显，须为 60 的整倍）、`longBreakInterval`、两个自动开关、`eyeReminderEveryRounds`。
- **护眼挂在阶段切换上**（2026-11-22 第二次修订）：「每 N 个番茄钟结束、进入休息时，遮挡屏幕并提醒看远处 20 秒」。
  原先的 `eyeReminderAtMinute`（专注第 M 分钟）已删除——那版会与阶段结束撞车，且带来"M 的上限跟着专注时长走"的跨字段耦合。连带改了 **AGENTS 铁律 6**。
- **退役键迁移（2026-11-22 21:20 补）**：`deny_unknown_fields` 让"删一个键 = 整份回默认"，而删的时候没剥旧键，实机第一次跑就撞上：本地存档仍带 `eyeReminderAtMinute`，启动即回默认，**每次读还各打一行错**，用户设过的 120s/60s/180s/间隔 2 全被盖成 25/5/15/4。
  现在规则是"删键必须同时登记"：`TimerConfig::from_stored` 先严格解析、失败且确有退役键才剥掉重试，`SettingsStore::load` 在入口做一次性迁移并写回。清单只收真写进过存档的名字，**拼错的键仍报错**（ADR-004 §4）。顺手删掉只有测试在用的 `TimerService::new`（空存档走 `restore` 就是新实例），编译零告警。
  遮屏本体属 M4，现在只存轮次，设置页那句 note 已直说。
- **范围的唯一权威在 Rust**（`models/timer.rs` 的 `normalized()`）。前端不夹取，写什么由返回值回填——输入 200 分钟会变成 120。
- **`deny_unknown_fields`**：拼错的键直接报错，不静默忽略。
- **界面**：时长与个数是直接键入的框（不用 `type=number`，它的 spinner 与滚轮在这个尺寸里只会误触）；护眼是一句话里嵌一个框——
  句子不动、只有数字可改，文案与调度才不会脱钩。

**C. M2 计时状态机（本轮新增）**

- **七个命令**：`timer_get_state` / `start` / `pause` / `resume` / `stop` / `skip` / `reset`，全部返回同一份 `TimerView`（状态 + 四个派生量：`totalSeconds` / `elapsedSeconds` / `fill` / `todayRounds`）。派生量在 Rust 出口算，前端不自己推（ADR-004 §7、ADR-006 §3.2）。
- **时间只有一处来源**：`Clock` 锚一对 `(Instant, unix 秒)`，之后全用单调时钟增量推算。用户改系统时间不会让计时跳变（ADR-004 §5）。
- **1Hz 调度**：`lib.rs` 起一条 `sleep(1s)` 线程调 `scheduler_tick`，只在 `running` 时推进；到点切换阶段后落盘 + 发 `timer:state-changed` + `timer:phase-changed`，否则只发 `timer:tick`。空闲阻塞在 sleep，零 CPU。
- **落盘只有时刻**：`timer.state`（status/phase/startedAt/deadlineAt/pausedAt/completedFocusRounds）**没有 `remainingSeconds`**——剩余 = `deadlineAt - now`（运行态）或 `deadlineAt - pausedAt`（暂停态），现算不落盘（ADR-004 §2.1）。暂停只钉 `pausedAt`、不动 `deadlineAt`；继续把冻结时长补回 `deadlineAt`。`restore` 因此不用纠正任何派生值，只校验自洽（缺时刻 → 回 idle，不许猜 0）。另一个键是 `timer.today`（本地日期 + 今日数），**建库后要删**，改由 `focus_sessions` 统计（ADR-007 §3）。
- **`finish_phase` 的 `was_idle` 判断**：`skip` 在 idle 时只翻阶段、不趁机开跑。漏了这条，用户点"跳过"会突然开始计时。
- **运行页**（`PanelView`）：阶段 / 自 / 已过（含百分比两位小数）/ 今日，四个 `dt-dd` 竖排；底部按状态给 开始 / 暂停·继续 / 结束。数据来自 `timer_get_state` + 两个事件。
- **柱体**：`bar.source: 'timer'` 的模块在 `runtimeSpec` 里被运行时数据覆盖（fill / phase / paused），宿主只认 `source` 不认 id；`refreshColumns` 与 `syncLayout` 分开，1Hz 刷新不重设窗口几何。
- **右键 = onToggle**：走 `bar.source` 判断要不要接，按状态 开跑 / 暂停 / 继续。
- **还没做**：SQLite 三表、`focus_sessions`（Session 记录）、`currentSessionId` 恒为 null、`timer:completed` 事件、ADR-004 §10 的 7 项跨进程测试（休眠/杀进程/改系统时间）。

接手第一件事：`pnpm tauri dev`，右键点番茄钟那条柱 → 应从 0 开始长；再右键暂停，柱体应变成**灰色断口**；等 25 分钟（或把专注改成 1 分钟）看是否自动进短休、运行页"今日"是否 +1、遮屏是否出现。任何一步不对，先看 `services/timer_service.rs` 的 `finish_phase`、`scheduler_tick` 的锁顺序（settings → timer → settings）与 `services/mask_service.rs`。

**D. 本轮（2026-11-22 深夜）：四个观感/行为问题 + 一个待验的遮挡问题**

- **暂停色与运行色分开**：`--phase-paused` 从 `#9aa0a6` 压到 `#6b7079`（比空态灰亮一档、比任何阶段色都暗），并在暂停态给柱条画**断口**（`BarRail` 的 `.halt`，4 vpx 实 / 4 vpx 空）。断口用 `height` 不用 `scaleY`：scaleY 会把图案一起拉伸（fill 10% 时断口变 40 vpx），而暂停期间进度是冻结的，这一次布局只发生一次。
- **兜底柱右键顺延**：`BarView.toggleTimer` 在点到没有 `onToggle` 的柱时，顺延给第一条 `bar.source === 'timer'` 的柱（ADR-003 §2.3 / §2.4.2 同步改）。原先右键兜底柱是"设计上无动作"，实测就是"坏了"。
- **面板按钮统一**：去掉主按钮的实心反白（它在暗色细线的页面里独占一块亮面、也比别的控件大一圈），高度/内边距/字号收进 `--btn-h` / `--btn-pad` / `--btn-font`，主次只差描边与文字色。
- **遮屏（M4）**：新增 `mask` 窗口（`tauri.conf.json` 常驻隐藏）+ `services/mask_service.rs` + `commands/mask.rs`（`mask_state` / `mask_dismiss`）+ `MaskView.vue`。配置从"七个键"扩到"九个键"：`eyeMaskSeconds`（3–120，默认 20）、`eyeMaskUnlockable`（默认开）、`eyeMaskUnlockAfterSeconds`（0–60 且 ≤ 时长）；`eyeReminderEveryRounds` 下限放到 **0 = 不遮屏**，否则"所有提醒可关"落不了地。到期由 1Hz 调度线程判定（不另起线程），`Instant` 计时、改系统时间不影响。
- **待验：柱体被遮挡后不自己回来**（打开"我的电脑"后柱消失，点桌面才回来）。柱窗是 TOPMOST，普通窗口理论上盖不住；`keep_topmost` 的 `is_covered` 只看柱之上（也就是 TOPMOST 带）的窗口，所以它**永远不会**因为一个普通窗口报"被压住"。可疑点是 WebView2/Chromium 的**原生遮挡检测**：透明窗口被整块遮住后渲染被挂起，恢复时又不主动重绘，于是看起来"消失"。下一步：给 `bar` 窗口加 `additionalBrowserArgs: --disable-features=CalculateNativeWinOcclusion`（或进程级 `WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS`）复现一次；若仍复现，再查 `EVENT_SYSTEM_FOREGROUND` 回调与窗口上屏之间的竞态（补一次 250ms 延迟重申）。**未改代码，等复现结论。**

**E. 左键 = 面板开关；遮屏到点收不起来（2026-11-23，均已实机自测）**

- **开关判定放在"点击"**：按下不改状态；松手后 `panel_toggle` 问系统可见性（`panel_service::hide_if_open`），可见就收起。判定放在按下会与"失焦即收起"抢跑，表现就是"按下关了、松手又冒出来"。
- **失焦收起排除柱体**：`lib.rs` 的 `Focused(false)` 里，前景是 `bar` 窗口就不收起——那一下是"开关面板"的第一步，收起只能由这次点击决定。
- **拖动结束收起面板**：拖动不产生点击，否则面板会停在柱体的旧位置。
- **遮屏收不起来（真 bug）**：`window.hide()` 对"用 raw `SetWindowPos` 显示的窗口"是空操作——tao 记的 `VISIBLE` 仍是 false，`hide()` 的 diff 为空直接返回。新增 `window_service::hide_forced`（raw `ShowWindow(SW_HIDE)`），到期与提前结束都走它。
- **自测**（`tmp/selftest.tmp.ps1`：release exe + `mouse_event` + 枚举窗口）：点柱→开；只按下不松开→**不关**；松开→关；再点→开；再点→关。遮屏 4 秒：t+58s 出现、t+62s 消失；提前结束：点按钮后立即消失。
- **插件概念已去掉**（ADR-002 2026-11-23 修订）：不做安装/卸载/市场/沙箱/清单/分仓，`MODULES` 就是注册表。原 ADR-012（插件那一版）已删除，编号不复用。

**F. 待办与计时（ADR-013，2026-11-23）**
- **面板加两页**：待办（`todo`，**不占柱**）、计时（`clock`，条目可上柱）。切换条顺序 = 番茄钟 / 待办 / 计时 / 我的；柱体顺序 = 番茄钟 → 计时（若有上柱）→ 兜底。
- **待办**：数组顺序即优先级（不存排序号），⇧ 置顶、✓ 完成移进历史、✕ 删除、点文字就地改（回车/失焦存、Esc 取消）；历史可恢复（回**末尾**）、单条彻底删除、清空要按两下（原生 `confirm` 会挡住 WebView 的消息循环）。
- **计时**（2026-11-24 合并了正计时/倒计时，见 I）：一条 = 内容 + 起点（`startedAt`）+ 周期（`durationSeconds`，有值时 1 秒到十年；**可为空**）。读数按目标（起点 + 周期，派生不落盘）所在的一侧读"还有…"或"已过…"；周期空着就是无限倒计时，只读"已过多久"。表单只填「周期数值 + 单位（秒/分/时/天/月/年）」，数值留空 = 没有终点；起点 = 此刻（取整到分）。⟲ 重开一轮 = 起点挪到此刻，「上柱」单选。
- **有周期才能上柱**：柱体画「已过 ÷ 周期」，过了目标满格转红；周期留空则按钮禁用并写明原因。没有条目上柱时那条柱**不存在**——柱数会变，`syncLayout` 要重报布局，别只改颜色。`barId` 指向没有周期的条目，Rust 归一化直接清成 `null`。
- **新色调 `deadline`**（`--tone-deadline`，蓝）：不能借阶段色，否则和恒在左边的番茄钟柱连成一条读不出边界的色带（柱间无缝隙）。
- **落盘**：`todo.board` / `clock.board` 两个键（整份 JSON）；四条命令 `todo_get` / `todo_save` / `clock_get` / `clock_save`；`clock_save` 广播 `clock:changed`。派生量（读数 / 剩余 / fill）不落盘，前端按 `Date.now()` 现算、1Hz 自刷。
- **面板两页**在 `src/components/panel/`，共用 `src/styles/panel-page.css`（`pg-` 前缀）。PanelView 只多了三个 `v-if` 分支和两行 import，**没有拆**——拆分仍是 §二 第 4 项。
- **已看**（2026-11-23 夜，截图确认）：长待办折行、上柱后柱体多一条蓝柱、退出重启后两页数据都在。
- **未验（实机）**：历史展开、取消上柱后柱体变窄。

**G. 面板放大与观感修订（2026-11-23 夜，已实机看四页）**

- **面板 300×420 → 360×480 vpx**（`panel_service::PANEL_W/H_VPX`）：待办与计时的文案进来后一句说明要折三行，题注和控件抢同一行；加宽后句子回到一到两行。高度只加到 480——520 时番茄钟运行页下面空出一大块，像没加载完。
- **`.panel` 改用 `height: 100vh`（+ `box-sizing: border-box`）**。`html`/`body`/`#app` 都写了 `height: 100%`，但 `.panel` 实测仍按内容高度收缩：短页（待办 / 我的）下半截是**透明窗口**，桌面壁纸直接透出来。窗口本身就是视口，视口单位不依赖父级链。必须定高而不是 `min-height`——`.body` 里要是有 `height: 100%` 的子块，只给下限时会退化成 auto。
- **待办行图标对齐首行**：`.list .pg-row { align-items: flex-start }`。多行待办时 ⇧ / ✓ / ✕ 原本垂直居中，看着像浮在段落中间。
- **文案收紧**：护眼那句 `每 {0} 个番茄结束、进休息时遮屏 {1} 秒` 现在一行放得下（原先"遮挡屏幕"会在 300 vpx 里拆成"屏 / 幕"）；休息后自动开始、遮屏提前结束、待办/计时两页的 summary 与结尾说明同步缩短；`「›」`替换掉渲染出来的反引号；两处 ASCII 直引号改「」。
- **截图里那块「激活 Windows」水印是系统叠加层**，压在面板之上、点不到，不是面板透明（像素采样确认面板底色 `#16181c` 铺满到窗口底边）。
- **实测手段**（`pnpm tauri dev` + 附着的 PS 脚本）：`tmp/panel-tour-attach.tmp.ps1` 逐页截图、`tmp/panel-scroll.tmp.ps1` 滚轮翻设置页、`tmp/panel-bg.tmp.ps1` 采样窗口像素。注意：刚 `show()` 出来的面板第一下点击会被"激活窗口"吃掉，脚本要点两次。
- **已看**（2026-11-23 22:50，release exe，`ui.scale = 1.3` → 面板 468×624 物理像素）：番茄钟 / 待办 / 计时 / 我的四页与番茄钟设置页，`.panel` 定高后短页不再透出桌面；番茄钟设置页的四个数字框回填的是默认 25 / 5 / 4 / 15，说明测试残留已被清掉（`timer.config` 曾被自测改成 60 秒专注 / 4 秒遮屏，`timer.state` 停在暂停，现均回默认）。
- **未验**：100% 缩放（`ui.scale = 1`）下这四页的观感；360 宽下长英文待办与超长标题的折行。
- **实测手段**：`tmp/panel-shot.tmp.ps1 -Tag x -Shots "0.235,0.088=todo;0.352,0.088=clock"`——起 release exe、点柱开面板、按"面板宽高比例"点击并逐张截图（比例换算自截图本身，不写死像素）。柱窗在**下边**时是 117×4（长 90 vpx × 1.3），脚本按"细长且 class 为 `Tauri Window`"识别。`Start-Process` 带重定向时会被 Bash 导出的小写 `https_proxy` 撞出「字典重复键」，先摘掉小写那份。
- **离线态不再画红框**（2026-11-23 22:58，用户嫌难看）：`--alert` 从"柱体 IPC 断开的描边"收回到**破坏性动作与错误文案**（删除 ✕、清空、命令失败）；柱体断开时 `fill` 退成 `--phase-idle`（与"这条柱还没开始"同一个灰）并隐藏暂停断口，起止刻度与兜底柱不动（ADR-003 §2.2）。理由：柱只有 2–6 vpx 宽，1 vpx 的内描边不是"框"，是把整条柱涂红。判定同时收窄——只有 `app_ping` 失败才算断开（几何命令失败不再误判），失败后 1.5 秒补问一次，成功就撤掉离线态。

**H. 2026-11-23 深夜：三处实机反馈**

1. **"没暂停，改完番茄钟设置，已过停止不动"（真 bug）**：`view` 的分母读的是**当前配置**，跑到一半把专注从 25 分钟改成 1 分钟，分母变成 60 秒，`remaining` 被 60 夹住，`elapsed = total - remaining` 卡在 0。存档可复现：`timer.state` 的 deadline 还差 25 分钟，`timer.config.focusSeconds` 已是 60。
   改法：总长分两种来源——`idle` 取配置，running / paused 取**承诺长度** `deadlineAt - startedAt`（ADR-004 §3 新增「分母」行）。为了让这个差恒等于开始那一刻的长度，`resume` 把 `startedAt` 与 `deadlineAt` **一起平移**（原先只挪 deadline，暂停过一次分母就多出停过的时长）。`startedAt` 的含义随之定为"已过 0 秒对应的墙上时刻"（ADR-004 §2.1、ADR-006 §3.2）。三条测试锁住：调短、调长、连续两次 pause→resume。
2. **面板不再"每次都跳设置页"**：面板窗口只隐藏不销毁，`page` 本来就是活的，但点**最外那条**（应用设置，最容易点到）以前会落到它的设置页。现在 `openRun` 遇到没有运行页的模块**不改页面**：那条柱只负责打开面板，回来还是上次那一页；应用设置从「我的」进（ADR-002 §2.3 规则 2/3 修订）。有运行页的柱照旧"点哪条开哪个"。
3. **正计时可上柱**：当时加了「上柱上限」，让无终点的条目也有分母。这条已被 I.2 的合并取代——现在只有"周期"一个字段，留空即没有终点。当时新增的 `fill.color: 'overdue'` 与 `--tone-overdue` 留着（ADR-013 §3.5）。

**I. 2026-11-24：字号层次、计时合并、周期可空**

1. **字号收成四档**（`tokens.css` 的 `--font-num/title/body/meta` = 18/13/12/10 vpx）：原先 10/11/12/16 混着挑，相邻两档差不到 1 vpx，等于没有层级。规则是"读数最大（这一页的答案）、标题次之（说的是哪件事）、正文与按钮同档（读得清点得动）、注解最小（说明性长文字只需被查到）"。PanelView 与 `panel-page.css` 里所有散落的 `calc(N * var(--vpx))` 字号都并进这四档；`--btn-font` 直接引用 `--font-body`。
2. **正计时与倒计时合并为一种计时**：`direction` 字段、「⇅ 反向」按钮、两条读数路径、"正计时不能上柱"的规则与文案全部删掉。模型只剩**起点 + 周期**，目标 = 起点 + 周期（派生，不落盘）。表单合一：内容 + 周期数值 + 单位（秒/分/时/天/月/年），目标是表单下的一行小字。
3. **周期可为空 = 无限倒计时**：空不是"还没填"，而是"没有终点"——读数只有"已过多久"，画不出比例所以不能上柱（按钮禁用并写明原因）。旧存档里"正计时未设上限"的条目从**丢弃**改为原样读成没有周期；`barId` 指向无周期条目时归一化清成 `null`。ADR-013 §3.1 改写，术语表把 `targetAt` / `anchorAt` 列为退役词。
4. **下拉框在暗色面板里白底亮字**：`select` 的弹出层由系统绘制，只写 `color-scheme: dark` 在 WebView2 里不够——`background` 与 `option` 的字色都要显式给（一处写在 `panel-page.css` 的 `select.pg-field`）。默认单位改为**天**，数值默认 1。
5. **周期数值允许小数**（同日）："3.5 时"就是 3 小时 30 分，只收正整数等于把换算推给用户。落盘仍是整数秒，校验看折算后的秒数（<1 秒报"至少 1 秒"、>十年报"最长十年"）；月/年的小数 = 整数月按日历 + 小数部分按**到达那个月的实际天数**折算（不按 30 天）。`splitPeriod` 回填保留两位小数，输入过 1.5 天就还写 1.5 天，不改写成 36 时（ADR-013 §3.3）。

**J. 2026-11-24 晚：计算器（ADR-014）**

- **新模块 `calc`**，排在 `clock` 之后（切换条与「我的」都跟这个数组顺序）：番茄钟 / 待办 / 计时 / **计算器** / 我的。`bar.renders: false`——柱体只表达比例，计算器没有比例可画；`settingsPage: null`；不落盘。
- **引擎 `services/calcService.ts`**：BigInt 有理数 + 递归下降。参考了给过来的那份实现，改了三处——① `formatDecimal` 拆成"精确/近似"两条出口，精确值去补位 0（`1+1` 是 `2`），近似值固定 20 位并置 `exact: false`；② 报错位置从 0 起改成第几个字（1 起），文案改「」引号；③ 入口加 `canonical()` 把 `× ÷ −（ ）` 翻成 `* / - ( )`。`calculate()` 返回 `{ok:true,text,exact}` / `{ok:false,message}`，不打异常——敲错括号不该进控制台。
- **`=` 之后按字符键开新算式**：不这样会静默算错（`1+2` 算完按 `3` → `1+23` = 26）。这条是显式状态 `replaceOnNextKey`，一句话写在按键区上方；`C` / `⌫` / 键盘直接改字都算"在编辑这一串"。
- **页 `components/panel/CalcPage.vue`**：算式右对齐带光标编辑（插入/删除都走 `replaceRange` 一条通路）、结果行定高两行内部滚动（长数字不顶走按键）、四列五行键位（`=` 在右下角）、按键 `mousedown` 阻止默认行为以免抢走光标。
- **25 条用例全过**（`tmp/calc-check.tmp.ts`，node 直接跑 TS）：`0.1+0.2=0.3`、`1/3` 出 `≈` 与 20 位、`1/3*3=1`（中间量不截断）、27 位整数乘 3、`1/0` 与括号不匹配的文案、`× ÷ −` 别名。
- **Rust 一行没动**：没有新命令、没有新键。

**K. 2026-11-24 晚：柱体厚度与页面度量失配（"起止刻度比兜底柱长 2px"）**

- **症状**：底边柱的起止刻度贴到屏幕边，兜底柱外沿差 2px，中间一条透明缝。
- **账**：截图 117×10（长度 117 = 90 × 1.3 对得上）。可 `settings.json` 是 `ui.scale 1.3` / `tickWidth 3` / `guardWidth 3`，页面画的却是默认的 2 / 2 / 3+3+2——厚度 10 = `round(8 × 1.3)`，页面 8 = `8 × 1`。**两侧用了不同的 `uiScale`**。
- **原因**：`BarView` 只在挂载时读一次 `getMetrics()`，还和 `getAnchor()` 挤在同一个 `try`；失败即静默落 `DEFAULT_METRICS`、无补读（只有 ping 有 1.5s 补问），而 `syncLayout()` 无论读到没读到都按"猜的柱宽"上报，Rust 用真实 `uiScale` 撑窗口。
- **改法**：① 两个读分开，`readMetrics()` 独立成函数；② 度量没读到就**不上报布局**，1.5 秒后补问一次，补到再补报（ADR-006 §2、ADR-011 §2.2）；③ 兜底柱 `flex-grow: 1` 吸掉厚度换算的零头，四条边上"主轴末端"都是屏幕边缘那一侧（ADR-003 §2.4.2）；④ 换边（`bar:anchor-changed`）也重读度量——兜底宽度按边存，不重读会拿上一条边的值画下去。
- **要验**：重启柱窗后厚度应为 `round((3+3+3) × 1.3) = 12` px、刻度与兜底柱都是 3.9 px，外沿齐平；改刻度/兜底宽度不需要重启，只看 `ui:metrics-changed` 那条路。

**L. 2026-11-24 晚：配置目录便携优先（ADR-005 §5）**

- 规则：`{exeDir}/settings.json` 存在就用它、读写都落这里；否则用 `{appDataDir}/Prismbar/.system/settings.json`；都没有就在 exe 旁边建；那里写不进去（Program Files 这类只读安装位）退回 appdata 并打一行错误日志。
- 实现在 `settings_service::resolve_dir`，`lib.rs` 的 `setup` 里判**一次**，判完的目录交给 `SettingsStore`——运行期不回头找第二个位置，两个存档同时存在也不会中途换边。
- 可写性用一次"建了立刻删"的探针（`settings.tmp.probe`），不碰 `settings.json` 本身：空文件会被 `load` 当成坏档改名，等于凭空造一个 `settings.corrupt.json`。
- 两条测试锁住：`portable_settings_beside_exe_win`（三档优先级 + 不留探针）、`unwritable_exe_dir_falls_back_to_app_dir`。
- **代价**（已写进 ADR）：便携态存档在安装目录里，NSIS 卸载删整个目录时连它一起删。
- **要验**：把现有 appdata 那份临时改名 → 启动应在 exe 旁边生成 `settings.json`（**首次改动才落盘**：`load` 只读，第一次 `flush` 才建文件）；再启动一次不报错；拷 exe + 存档到别的目录启动，读到的应是同一份配置。

**M. 2026-11-24 晚：应用图标（换掉脚手架默认的黄青双环）**

- **形状**：1024×1024 直角暗底（`#17191d`）+ 三条贯穿全高的柱，色序 橙 `#f07e35` / 青绿 `#76b790` / 蓝 `#6b8ff0`；每条先在柱位铺轨道色 `#23262b`，再从底边填到 86% / 42% / 66%——就是产品里"轨道 + 已过占比"的正面投影，颜色直接取 `tokens.css` 的阶段色与 `deadline` 蓝，不另起一套品牌色。
- **生成**：`tmp/make-icon.tmp.py`（标准库 `zlib`+`struct` 直接写 PNG，不引依赖）→ `pnpm tauri icon tmp/icon-final.tmp.png` → `src-tauri/icons/` 全套（`icon.ico` 含 16/24/32/48/64/256、`icon.icns`、各 `Square*Logo`）。它顺带产出的 `icons/android`、`icons/ios` 已删（V0.1 不做移动端），`icons/64x64.png` 留着。
- **exe 图标走哪条路**：`bundle.icon` 只作用于安装包；exe 自身的图标由 `tauri-build` 在 build.rs 里把 `icons/icon.ico` 写成 PE 资源（`target/release/build/prismbar/*/out/resource.lib`），链接时进 exe。
- **坑（实测踩到）**：`tauri-build` 的 rerun 只盯 `tauri.conf.json` 与源码，**不盯 `icons/`**。只换图再 `cargo build` 只会重新链接、沿用旧 `resource.lib`——第一次重建出来的 exe 图标仍是黄青双环。换图后必须 `touch src-tauri/build.rs`（或改一次 `tauri.conf.json`）让资源重生成。
- **验证**：`tmp/extract-exe-icon.tmp.py` 在 exe 里搜 PNG 帧，六档尺寸（16/24/32/48/64/256）与 `icon.ico` 的字节数逐档一致即已嵌入。

**N. 2026-11-24 深夜：工具箱（取色 + 截屏，ADR-015）**

- **新模块 `tools`**，排在 `calc` 之后：切换条六项（番茄钟 / 待办 / 计时 / 计算器 / 工具箱 / 我的），宽度账约 300 vpx < 可用 336，「我的」仍贴着右边。
- **一页方块卡片 + 各自窗口**：卡片三列（`aspect-ratio: 1`，名称 + 一句说明 + 右下角 `↗`/`待做`），点开 `tool-color`（320×520）或 `tool-shot`（320×300）。窗口懒创建、× 只隐藏；位置走抽出来的 `panel_service::place_window`（与面板同一条几何，尺寸是参数）。
- **取色**：藏起柱体/面板/工具窗口 → 等一帧 → 独立线程挂 `WH_MOUSE_LL` + `WH_KEYBOARD_LL` → 左键 `BitBlt` 1×1 取样并**吞掉这次点击**，右键或 Esc 取消 → 卸钩、复原窗口、再广播。窗口藏着期间没有视觉反馈，所以不发 hover 事件。
- **截屏**：GDI 抓主屏 → 24 位 `CF_DIB` 进剪贴板 + PNG 存 `图片\Prismbar\截屏-<本地时间>.png`；`ShotView{width,height,copied,file}` 两条去向各自成败，只成一条时界面说清是哪一条。
- **快捷键 `Ctrl+Alt+S`**：独立线程 `RegisterHotKey(NULL, …)`，`WM_HOTKEY` 进它自己的消息队列，面板没开也生效；注册失败由 `shot_hotkey` 回报，界面写「被占用」。
- **世界名色 26 个**（品牌 8 / 颜料 8 / 年度色 6 / 学府 4），数据在 `src/data/famousColors.ts`；一个名字只给一个色值，出处写在 `note` 里，点色块 = 选中 + 复制。
- **录屏只占位**：卡片可见不可点，理由见 ADR-015 §6（抓帧 + 编码 MP4 是独立里程碑）。
- **Rust 新增**：`services/color_service.rs`、`services/tool_service.rs`、`commands/color.rs`、`commands/tool.rs`；`window_service::show_forced`（raw 显示、不抢焦点，与 `hide_forced` 成对）、`disable_transitions` + `flush_composition`（见下一节）。
- **依赖**：`png 0.18`（ADR-005 §1 已登记）；`windows-sys` 加 `Win32_Graphics_Gdi` / `Win32_Graphics_Dwm` / `Win32_System_DataExchange` / `Win32_System_Memory` 四个特性。
- **测试**：83 passed（新增两条：PNG 的行序与通道、HEX 格式校验）。
- **实机验证揪出的一个真 bug**：第一次截出来的 PNG 里右侧有一个**半透明的截屏窗口残影**——`ShowWindow(SW_HIDE)` 之后 DWM 还有一段淡出动画，150 ms 时窗口正处在淡到一半的状态。修法是两条：建窗时 `DwmSetWindowAttribute(DWMWA_TRANSITIONS_FORCEDISABLED)` 关掉过渡动画（柱体 / 面板 / 工具窗口四处都调），藏完再 `DwmFlush` 等合成器吐出新一帧（`color_service::wait_hidden_frame`）。改完复测：残影没了，柱体与工具窗口都不在图上。
- **已验证（实机，2026-11-25 凌晨）**：
  - 工具箱页三张卡片正常；点卡片开出 320×520 / 320×300 的独立窗口，贴柱体内侧、顶端对齐，屏幕不够高时自动上移（520 vpx 在 768 高的屏上被夹到 y=92）。
  - 点色卡 → 剪贴板变成 `#0ABAB5`，上方色块与「已复制 #0ABAB5 · 蒂芙尼蓝」同步。
  - 吸管：点下去窗口立刻藏起来 → 在 (200,600) 点一下 → 剪贴板拿到 `#747474`，与事先采样的像素**完全一致**；窗口随后回到前台。在 WorkBuddy 侧栏的会话条目上取色，会话**没有**被切走，说明那一下点击确实被吞了。
  - 截屏按钮与 `Ctrl+Alt+S`（面板全关时）都产出 1366×768 的剪贴板图 + `图片\Prismbar\截屏-*.png`，图里没有柱体、面板或工具窗口。
  - 工具窗口的 `×` 只隐藏：窗口仍在（`IsWindowVisible=false` 但窗口对象还在），因此再点卡片是同一个页面、同一个已选颜色（同一条结论的两面，第二次打开没有单独点验）。
- **验证方法**：`tmp/tools-flow.tmp.ps1`（开面板 → 工具箱 → 点卡片）、`tmp/verify-pipette.tmp.ps1`（吸管全流程 + 像素比对）、`tmp/verify-shot.tmp.ps1` / `tmp/verify-hotkey.tmp.ps1`（截屏与快捷键）、`tmp/verify-leak2.tmp.ps1`（取色前后各截一张，比对侧栏高亮）。这批脚本连同 `tmp/crop.tmp.ps1`、`tmp/pixel.tmp.ps1` 一起留着，下轮改窗口几何能直接复用。
- **顺带发现（不属本轮）**：这台机器上屏幕是 1366×768、任务栏常显，而柱体的锚点夹取用的是**整块显示器**而不是工作区——`edge: bottom` 时柱体正好落在任务栏底下，点不到。测试期间临时改成 `edge: right` 才验得下去，验完已把 `settings.json` 还原。是否改成按工作区夹取，留待下一轮定。

**O. 2026-11-24 深夜：柱体启动顺序 + 面板首次点击（已实机自测）**

四个原因叠在一起，表现为「重启后计时柱不见了」「上柱要点两次」「第一次打开好久才渲染正常」：

- **① 状态下得比窗口晚（根因）**：Tauri 的动作顺序是「建 `tauri.conf.json` 里的窗口 → 跑 `setup`」，而 `app.manage()` 只能在 `setup` 里做。于是柱窗的页面先跑起来、开始调 `ui_get_metrics` / `timer_get_state` / `clock_get` / `window_get_anchor`，**四条全报 `state not managed`**（前端 console 抓得到原文）。计时板读不到 → `clockBar` 恒为 null → 计时柱不存在，而这几条读都只发生在挂载那一刻，之后没有任何路径再补。修法：两个窗口在配置里改 `create: false`，`lib.rs` 里**先 manage、再亲手建柱窗**（`WebviewWindowBuilder::from_config`）。
- **② 遮屏窗在启动时建**：第二个 WebView2 窗口的建窗代价本机实测 4 秒级，它排在柱窗之后，于是柱体被拖到 9 秒后才露面。修法：`mask_service::ensure` 按需建，启动 6 秒后由后台线程预热一次（第一次真遮屏时不该"现建现闪"）。
- **③ 第一帧按默认布局显示**：默认布局只有一条柱（3 vpx），窗口约 4px 高，柱条两端的起止刻度就把它吃满——看上去就是"柱全没了"。修法：`bar_set_layout` 第一次到达时才 `show()`，另留 2 秒兜底（前端挂死时柱体仍会出现）。
- **④ 面板首击被系统吃掉**：`bring_to_front` 只把**顶层窗口**设成前台，焦点仍停在外层 `HWND` 上，用户第一下点击被拿去"激活 WebView2 子窗口"，页面收不到。表现为点页签第一下不切页、点「上柱」第一下没反应。修法：`window_service::focus_webview` 按类名找 `Chrome_WidgetWin_*` 并 `SetFocus`（按需 `AttachThreadInput`）。
- **顺带**：`BarView` 的启动读取收成一条 `loadStartup`，按 200 / 600 / 1500 ms 递增补问（原先只有度量和 ping 补问、固定 1.5 秒）。现在正常情况下一次就读全，补问只在宿主的 `manage` 真迟到时兜着。
- **实测（本机，`pnpm tauri build --no-bundle` 产物）**：柱窗首帧 **117×12**（3 条柱，不再有 4px 的错帧），从启动到可见 5–8 秒，其中 4–6 秒是 WebView2 建窗本身；前端 console 零错误。端到端：点柱开面板 → 点一下「计时」页签即切换（`document.hasFocus() = true`）→ 点一下「上柱」即落盘 `barId`，柱体随之 8px → 12px。
- **坑（重要）**：`cargo build --release` 打出来的 exe **不带内嵌前端**（缺 `custom-protocol` 特性，二进制里搜不到 `dist/assets/*` 的文件名），它会去加载 `http://localhost:1420`——没起 Vite 就是一张白页，起了 Vite 则读的是 dev 页面。**只有 `pnpm tauri build --no-bundle` 是可交付产物**。上一轮记的"冷启动 5–7 秒才显示"多半是这个假象（页面在等一个不存在的 dev server），不是 Defender。
- **自测脚本**（都在 `tmp/`）：`run-cdp.tmp.ps1`（带 9222 启动 + 轮询窗口矩形与可见性）、`cdp-console.tmp.mjs`（抓柱窗 console）、`cdp-targets.tmp.mjs`（列所有页面及其 DOM）、`e2e-up.tmp.ps1`（点柱 → 点页签 → 点一次上柱 → 读盘上 `barId`）。**PS 脚本里的中文注释必须让文件带 UTF-8 BOM**：PowerShell 5.1 按 ANSI 读无 BOM 的 UTF-8 时，某个双字节组合会把后面的字节读成引号，整个脚本解析失败（`Add-Type @"…"@` 首当其冲）。

**P. 2026-11-25 凌晨：实机探针脚本收进 `scripts/`**

- 上一轮验工具箱时写的那批 `tmp/*.tmp.ps1`，每个都自带一份 `Add-Type` + 找窗口 + 点坐标，还把 `1920×1080` 和 `tmp\` 路径写死。收成 `scripts/`：一个 `ui-lib.ps1`（点源）+ 七个脚本，用法见 `scripts/README.md`。
- **坐标不写死像素**：`$UI` 存的是「实测像素 ÷ 该窗口的实测宽（高）」，随 `ui.scale` 自动缩放；只有布局本身变了才要重测，用 `measure-tabs.ps1`（扫标签栏亮像素、按字距拼回标签）量。
- **窗口靠尺寸带分类**（`$Bands`）：遮屏是整屏 1920×1080、会被误认成面板，隐藏态又是 480×320、会被误认成截屏窗；两个上界都要有。
- **两个探针自身的坑**：① PowerShell 变量名不分大小写，`capture.ps1` 里 `$x = [int]$xy[0]` 会把 `-X` 参数覆盖掉；② `@($start, $x - 1)` 里逗号优先级高于减号，会被解析成 `($start, $x) - 1`，必须写成 `@($start, ($x - 1))`。
- **冒烟（2026-11-25 07:1x，`pnpm tauri build --no-bundle` 产物）**：`open-tool` 开窗 416×676 @1018,20；吸管 `match=True`（`#5D5D5D`，采样前必须先把光标挪到落点，否则 hover 高亮让两次取的不是同一个颜色）；截屏按钮与 `Ctrl+Alt+S` 都出剪贴板图 + PNG、图里无残影；关窗重开 `same_hwnd=True` / `clip_kept=True`。
- **顺带发现一个真缺陷**（未改，记在 §二）：`capture_screen` 用 `SM_CXSCREEN` 取主屏尺寸并从 (0,0) 抓，本机双屏（1920+1366）截出来只有 1920×1080，副屏整个丢失。

**Q. 2026-11-26：单实例、模块排序、覆盖层、番茄钟界面、计时模型** —— **五件都已落地，等实机验**

五件事一起定，全部先改文档再改代码。文档落点：ADR-016（新）、ADR-017（新）、ADR-004 重写 §2/§3/§9/§10、ADR-002 §2.3/§2.4、ADR-003 §2.2、ADR-005 §5、ADR-006 §2/§3.2/§4、ADR-007 §1/§3/§6、ADR-010 §4.1、ADR-015 §2/§3/§4/§6/§7、GLOSSARY。

1. **单实例 + 配置文件改名**（ADR-016）：`prismbar.json` + `prismbar.lock`（dev 用 `prismbar.dev.lock`），与 exe 同目录、同名不同后缀；exe 旁不可写退回 `{appDataDir}/Prismbar/`，文件名不变。锁用独占句柄（`share_mode(0)`），**文件在不在不算数**，退出不删，只有共享冲突才拦。被拦时只弹一句「已经在运行，无需重复启动」然后退出，**不唤起面板**。检查点在 `run()` 第一行，早于 `Builder`。旧 `settings.json` 一次性改名成 `prismbar.json`，旧的留 `.bak`。
2. **「我的」模块排序**（ADR-002 §2.4）：拖动行首**三道杠**把手（CSS 三根 1px 横线，不用 `☰` 字符），store `modules.order`，命令 `module_reorder(ids)`（ADR-006 早登记过，本轮实现）。**排序与上柱解耦**：柱的组成与顺序取 `MODULES` 声明序，排序只改切换条与列表。兜底柱钉末位。行结构从"整行一个 button"拆成"把手 + 主区"，否则拖拽与点击抢同一个 `pointerdown`。
3. **覆盖层**（ADR-017）：`mask` 窗口改名 `overlay`，一个窗口铺满虚拟屏，四模式 `pick` / `shot` / `record` / `mask`。取色走**全透明的实时屏幕**（不截图、不藏窗、不挂钩子），光标用 CSS `cursor: url()` 换吸管；框选截屏压暗 + `box-shadow` 挖洞 + 十字光标，**可跨主副屏**，确认后藏一次再抓；框选录屏只交矩形；遮屏合并进来并**铺满所有屏**。坐标一律 `GetCursorPos`，DOM 只报时机。柱体在覆盖层期间暂停"重申 TOPMOST"，否则会浮到覆盖层上面。顺带把 `capture_screen` 改成虚拟屏。
4. **番茄钟界面**：面板的「开始」按钮在未开始与暂停时都用同一个文字与命令分派（不再有「继续」），两者在界面上不区分；**柱体起点刻度**在未开始/暂停时切成尖朝内的三角（`BarSpec.startable`，`clip-path`，不新增 DOM），运行中恢复方块；起止刻度改成不透明、取 `var(--phase-idle)`。
5. **计时模型换秒表模型**（ADR-004）：存档从 7 字段变 6 字段（`phase` / `total` / `lastStart` / `accumulated` / `completedFocusRounds` / `currentSessionId`），删 `status` 与 `is_coherent`；`resume()` 缩成一行（`lastStart = now`）；旧存档无损换算（`accumulated = total − (deadline − now|pausedAt)`）。

**落地情况**：`services/single_instance.rs`、`commands/module.rs` + `services/moduleService.ts` + `PanelView` 的把手拖拽、`services/overlay_service.rs` + `commands/overlay.rs` + `OverlayView.vue`（`MaskView.vue` 并进 `components/overlay/MaskStage.vue`）、`BarSpec.startable` + `BarRail` 的三角、`models/timer.rs` 六字段 + `timer_service` 的 `settle/elapsed`。门：`pnpm check` 绿、`cargo test` **97 passed**、零告警。

**要验（实机）**：第二个实例只弹提示且第一份不受影响；dev 与 release 两把锁互不相干；拖动手感与落盘顺序；取色时覆盖层压住柱体、吸管光标、点击不漏到下层、取完焦点回原窗口；框选跨两块屏且截图边界准确；`Ctrl+Alt+S` 仍可用；遮屏盖住所有屏；未开始/暂停时**起点刻度**那个尖朝右的三角在 2–6 vpx 下仍看得出是三角（它是柱上的一段，不是按钮，没有点击区）。


1. **M2 剩下的持久化**（ADR-007）：**配置块与状态机都已完成**（七个 `timer_*` 命令 + `timer.config` / `timer.state` / `timer.today` 三个键）。剩下 SQLite 三表、`focus_sessions` 落每条 Session、`currentSessionId`、ADR-004 §10 的 7 项恢复测试（休眠 / 杀进程 / 改系统时间 / 跨天）。
   `timer.state` 与 `timer.today` 进库时键名不变，前端不用动。`todo.board` / `clock.board` 两个键同批搬（ADR-013 §4）。
2. **装饰层 `frame`**：`edge-strip` 已随细条做完，`frame` 等真有模块需要时再实现。
3. **应用设置还差的两项**（ADR-002 §2.5 暂不列）：打开数据目录（要 `opener` 能力）、恢复默认（只在真有人要求时加，它会一键抹掉调好的兜底宽度）。
4. **`PanelView.vue` 拆分（1311 行）**：一个文件里塞了运行页 / 设置页 / 我的页 + 表单引擎 + 步进器 + 模板字符串解析 + 键盘处理。按页拆成三个 SFC + 一个 `usePanel` composable；`templateParts` / `inlineKey` 抽到 `modules/host/`。这是 JS 侧该承担的复杂度，拆完 Rust 一行不动（ADR-005 §4）。
5. ~~截屏只抓主屏~~ **已修**（2026-11-26）：`capture_screen` 改用虚拟屏矩形，见 Q.3。

**R. 2026-11-26 第二轮：起点刻度的三角 + 框选变成贴图** —— **已落地，等实机验**

实机反馈带出来的两件事，加上一句"截图应该是贴图"。全部先改文档再改代码。

1. **起点刻度的三角重画**（ADR-003 §2.2）：第一版塞进 `tickWidth`（默认 2 vpx）那一段，底 8、高 2，是几乎看不见的扁楔子；第二版改成 `aspect-ratio` + 13.4% 顶点，等边了，但三角压在柱头上、还盖住柱起点 6 vpx。现在三角宽 = 0.866 × 柱厚，起点刻度跟着变宽，**窗口在起点端多出一段同宽的透明区**（`BarLayout.lead`，随 `bar_set_layout` 上报，不落盘）——三角完整站在刻度里、尖顶着柱的起点，柱的长度与位置一像素不动。颜色 `--tick-start: var(--phase-focus)`（橙），离线退回刻度灰。
2. **截屏入口合并成一个**（ADR-015 §2、§4）：`tool-shot` 窗口删掉（`ToolShotView.vue`、`TOOL_WINDOWS` 里的那条、能力文件、`shot_capture` 命令、前端 `captureShot` 一并删）。工具箱的「截屏」卡片点开就是框选；整屏只剩 `Ctrl+Alt+S`——那是键盘动作，不该要人先找窗口。
3. **框选结果变成贴图**（ADR-015 §4.1）：抓下来的那一块不再直接进剪贴板/写盘，而是变成一个 `pin-N` 窗口——图是选区的物理像素、在选区原处，整张图可拖（`startDragging`），悬停出现三个按钮（复制 / 保存 / 关闭），可以反复截、同时存在多张。像素留在 `pin_service::Pins` 的内存里，`pin_image` 返回 `tauri::ipc::Response`（原始字节 → `ArrayBuffer`）给页面做 blob URL。
4. **贴图的按钮挪到图外**（ADR-015 §4.1 / ADR-006 §2.1）：窗口 = 图 + 一条 24 CSS px 的**工具带**，三个按钮与「已复制 / 已保存」都放在带里，不再压截图内容。带默认在图上方，选区顶部离屏幕顶不够一条带时落到下方——判屏幕几何的是 Rust，页面先用新增的 `pin_layout` 问方向、排好版再报 `pin_ready`。
5. **修掉双击确认的坏路径**（ADR-017 §4.2）：第一版每次 `pointerdown` 都清掉前端选区并把起点压成一点，双击得到两个 0 面积选区，`confirm` 永远拿不到矩形——实机表现就是"能框、按了没反应、面板也没消失"。现在确认交给真的 `dblclick`，Rust 记住上一次非空选区（`Session::last`）兜底。
6. **失败可见**：抓帧失败、贴图窗口建不起来、两条去向都失败——一律 `shot:failed` 带文案回面板，不再只写日志。

**门**：`pnpm check` 绿、`cargo check --release` 零告警。

**要验（实机）**：起点三角在 2–6 vpx 下是不是真的读得出等边、橙色在深浅壁纸上都看得见、暂停时它有没有挡住断口、**尖是不是正好顶着柱根**、按下开始/暂停时柱有没有跟着变短或跳动（窗口在起点端长短，柱应当一动不动）；框选后贴图是否**严丝合缝盖在原位置**（混合 DPI 下也要对）、拖动跟手、三个按钮在**框外**的带里、选区贴着屏幕顶时带落到下方、复制能粘、保存落 `图片\Prismbar`、关掉后像素释放（**已知代价**：那条透明带仍然吃点击）；连截三张时三张都在、互不干扰；上一张贴图会不会被下一张截进去（现在是**会被截进去**，只有 1 px 边与悬停按钮会露出来）。

**S. 2026-11-27：贴图出来慢（PNG 编码 + 主线程 + 取帧时机）** —— **已落地，等实机验**

一句"截图后的窗口展示怎么这么慢"。量下来慢的不是窗口，是 **PNG 编码**：`png` 的默认档是 Adaptive 滤波器 + deflate level 6，一张 1200×800 要 1.16 秒、4K 要 9.8 秒（debug 下 1200×800 是 13.8 秒），而它正好卡在 `pin_ready` 之前——编码不完，窗口不显示。基准工程在 `tmp/pngbench.tmp/`（`cargo run --release` 可复跑，4K 那一档约 10 秒）。

1. **贴图不再走 PNG**（ADR-015 §4.1）：新增 `color_service::encode_bmp`，把 `Capture` 的 BGRA 直接拼成 32 位 BMP——行序本来就是 `BI_RGB` 自下而上，拼 54 字节文件头即可，零编码。alpha 字节 BitBlt 不写（是 0），统一补满 `0xFF`，不把"能不能看见"寄托在解码器身上。`pin_image` 返回 BMP 字节，页面 blob 的 mime 改成 `image/bmp`。代价是 4 字节/像素（4K 约 32 MB），走原始 IPC 只是一次拷贝。
2. **落盘 PNG 换快档**（ADR-015 §4）：`encode_png` 显式 `Compression::Fast`（fdeflate），4K 从 9.8 秒降到 0.27 秒，文件大约大五成。默认档那个数按"保存"等十秒不可接受。
3. **三个命令离开主线程**（ADR-006 §2.1）：`pin_image` / `pin_copy` / `pin_save` 标 `async`（Tauri 的 `sync_threadpool`）。之前它们按默认在 IPC 那条线程（Windows 上是主线程消息循环）上同步跑完，那段时间整个应用不重绘。`pin_layout` / `pin_ready` / `pin_close` 保持同步。
4. **框选取帧挪到压暗层露面之前**（ADR-017 §4.2）：`overlay` 打开时先藏柱体 / 面板 / 工具窗、等一帧、抓一整帧虚拟屏，然后才显示；确认时用 `color_service::crop` 从内存里裁，不再"藏一次 + `DwmFlush` + `BitBlt`"。`Session` 新增 `frozen`（原点 + 整帧）与 `hidden`（藏起来的窗口），`close_with` 统一恢复——成功、取消、失败三条路都走它，不会留下"面板再也不回来"。
5. **裁剪越界直接报错**：虚拟屏在抓帧与确认之间变过（拔显示器、改分辨率）时报「选区超出了抓下来的那一帧」，不裁一块错位的图。

**门**：`cargo test` 102 通过（新增 `crop` 两条 + BMP 一条）、`pnpm check` 绿。

**要验（实机）**：框选后贴图是不是**几乎立刻**出现（release 应在 0.2 秒量级，dev 下也只是一次拷贝）；贴图内容对不对（BMP 若被解码器当透明就整张看不见，alpha 已补满）；顶部工具带与三个按钮位置不变；复制 / 保存仍可用且不卡界面（保存的 PNG 文件名与目录不变）；框选期间柱体与面板保持隐藏、取消后回来；`Ctrl+Alt+S` 仍走原时序（那条路没改）。

**已知代价**：框选期间看到的是活的屏，交出去的是露面之前那一帧（相差约一到两帧）；那一帧一直占着整块虚拟屏的位图，确认或取消才释放。

**T. 2026-11-28：贴图的标题栏与边框** —— **已落地，等实机验**

实机回执：贴图上方是一条白边、按钮几乎看不见、截完的图没有边框，关闭图标带着圆圈显得小。

1. **白边改成深色标题栏**（ADR-015 §4.1）：那条带原先是透明的，窗口本身不透明，漏出来的就是白底。现在 `.bar` 用 `--panel-bg` 铺满，**整条按住就能拖**（`startDragging`；按钮上 `pointerdown` 停传播，不然一按就开始拖窗口）。
2. **按钮加宽、占满栏高**：16 × 16 → **30 × 24**（高 = 整条栏），贴右、无内边距、常驻可见——它现在是一条标题栏，按钮藏起来只剩一条黑边。分隔线用内阴影，不用 `border-left`（那会把 30 px 挤成 29 px）。
3. **关闭图标只留叉**：去掉圆圈，叉的跨度从 6 px 放到 7.6 px（14 px 图标里）。
4. **边框加上**：之前 `inset` 阴影挂在 `<img>` 上，实机看不到——`<img>` 是替换元素，图的内容画在背景与内阴影之上，边被盖住了。改成 `.pin::after` 一层 `inset: 0`、`pointer-events: none` 的覆盖层，1 px 框画在整个窗口上。

**门**：`pnpm check` 绿、`cargo check --release` 零告警。

**要验（实机）**：标题栏是不是深色、按住能不能拖、按钮悬停有没有反馈；三个按钮是否占满栏高、宽度够点；关闭只剩一个叉；图的四周有没有 1 px 框（深色与浅色壁纸各看一眼）；截图内容有没有被压到（栏在图外、框是覆盖层，图应当一像素不动）。

**U. 2026-11-28：点「开始 / 暂停」卡死、edgewebview2 内存暴涨** —— **已修，未实机验**

用户回执：面板点开始或暂停后界面卡住；内存接近 100%、CPU 中断 95%、`msedgewebview2` 900 MB 级。

- **根因**：`BarView.vue` 的 `refreshColumns()` 与 `syncLayout()` 互相触发。前者在 `leadOf(columns) !== reportedLead` 时调 `syncLayout()`，后者**第一行**又调 `refreshColumns()`；而 `reportedLead` 在 `await bar_set_layout` **返回之后**才更新。开始 / 暂停让 `spec.startable` 翻转（未开始与暂停是三角、运行中是方块），起点让位在 0 与 ≈5 vpx 之间变，于是这两个函数在第一个 `await` 之前同步递归——每次还各跑一遍 `buildColumns`，一根调用栈直接压到溢出，每点一下堆一遍。
- **为什么此前没暴露**：让位只在 `startable` 翻转时变；运行中每秒的 tick 让位恒定，1Hz 刷新不触发这条判定。
- **改法**：拆成三个单向函数——`rebuildColumns()`（只重算，不做判定）、`syncLeadIfChanged()`（变了才报，且**正在报的那个值不算变**）、`refreshColumns()`（前两者）。`syncLayout()` 改调 `rebuildColumns()`，不再走会判定的入口；新增 `leadInFlight` 记在报中的让位，`finally` 清掉（上报失败时下一次事件还能重试）。
- **门**：`pnpm check` 绿。**未启动应用**（用户要求：启动会拖垮 WorkBuddy）。
- **要验**：连点开始 / 暂停十几次，界面不卡、任务管理器里 `msedgewebview2` 内存回落。

**V. 2026-11-28：橙色三角不再顶动柱体，改成让位恒留** —— **已改，未实机验**

用户回执：三角出现时会把整个柱体顶走；它该"自己往后退"。

- **为什么会被顶走**：上一版的起点让位（`lead`）随 `startable` 翻转（暂停 / 未开始 > 0，运行中 0）。贴屏幕起点边、长度顶满时 `rect_with_lead` 的 clamp 兜不住那一段，窗口整体平移，柱跟着走。
- **改法**：让位**恒留**。CSS 里起点段 `flex-basis` 恒取 `max(tickWidth, 0.866 × 柱厚)`，透明；实心起点刻度改画在这段的**内侧末端**（`::after`，贴着柱），有三角时让位（`display: none`）。`leadOf` 改判"字段在不在"（`spec.startable !== undefined`），不看它的值——后者正是随状态翻转的东西。
- **结果**：开始 / 暂停**完全不改窗口几何**（`lead` 只随柱宽与 `tickWidth` 变），柱的长度与位置一个像素不动；三角只是填进本来就空着的段。
- **代价**：柱的起点标记离屏幕起点边约 `0.866 × 柱厚 − tickWidth`（默认 2 vpx 厚的柱约 2–3 vpx）——这段以前是三角专用、运行中是 0，现在恒留。这是"三角不推柱"必须付的账。
- **门**：`pnpm check` 绿。
- **要验**：暂停 / 开始来回切，柱的起点与长度一动不动；运行中起点那个小缺口看不看得出来（四条边各看一眼）；调 `tickWidth` 与柱宽后让位跟着变，三角仍是等边。

**W. 2026-11-28：1Hz 调度改成对齐整秒；5% CPU 的来源定位** —— **已改，未实机验**

用户回执：番茄钟的计时应该按「到下一个整秒还有多久」排 `setTimeout`，不该是固定 1 秒；另外问 5% CPU 是否过高。

- **改法（三处，同一件事）**：
  - Rust 调度线程：`sleep(1000)` → `sleep_until_next_second()`（`lib.rs`），睡到墙上时钟的下一个整秒，多等 1 ms 防早到。
  - `Clock`（`clock_service.rs`）：锚点定在**启动那一刻所在整秒的起点**（往回挪不到 1 秒），于是 `Clock::now()` 跨秒就是墙上时钟跨秒。不这么改，Rust 的"秒"与前端的"秒"恒差启动时那个小数位，整秒对齐也就只对齐了一半。顺带把 `unix_now()` 换成 `epoch_now() -> (秒, 秒内小数)`：**一次** SystemTime 读出两个量，两次读正好卡在边界时会得到"秒是上一秒、小数是下一秒"。
  - 前端两处：`BarView.vue` 的 `setInterval(1000)`、`ClockPage.vue` 的 `setInterval(1000)` 都换成 `1001 - (Date.now() % 1000)` 的 `setTimeout` 自续。`clockBarNow()` 也改成只读一次 `Date.now()`。
- **为什么固定 1 秒不行**：相位定在启动那一刻（可能每 .37 秒一跳），每轮还要多花上调度延迟——`setInterval` 与 `sleep` 都会累积漂移。整秒对齐后，"`Clock::now()` 跨秒 / `timer:tick` 发出 / 柱体推进"三件事落在同一刻，面板数字与柱体不再一秒里动两次、下一秒不动。
- **5% CPU 的主嫌不是这两个定时器**（1Hz 回调是微秒级）。主嫌是 `.fill` 的 `transition: transform 1s linear`：填充每秒变一次，过渡正好也是 1 秒，于是合成器**永远在跑 60 fps**，一刻不停。这个窗口是全透明 + 始终置顶，DWM 每帧都要合成它。**可判伪**：计时停下来（没有柱在填充）时 CPU 应该掉到接近 0；若仍 5%，那就是别的东西，得重查。
- **结论：去掉过渡，每秒跳一格**（用户 2026-11-28 定）。连带把"最小粒度一秒"落到全程序：
  - `BarRail.vue` 的 `.fill` 去掉 `transition` 与 `will-change`。
  - `MaskStage.vue` 的 4Hz（`setInterval(250)`）改成踩整秒自续的 `setTimeout`，去掉 `transition: width 0.25s`；并且**只在遮屏显示期间走**（覆盖层窗口预热后一直藏着，没显示就不该每秒醒）。
  - 复查结果：`src/` 下**零 `transition` / `animation` / `@keyframes`**，周期性的定时器只剩三处 1Hz 整秒对齐（柱体、时钟页、遮屏）。其余 `setTimeout` 都是一次性的（启动补问、`app_ping` 补问、提示语 1.6 s、清空历史按两下 3 s），不是节拍。
- **门**：`pnpm check` 绿、`pnpm build` 绿、`cargo check --all-targets` 零告警、`cargo test` 102 通过。
- **要验**：空转 CPU 是否掉到接近 0（这是 5% 判伪的那条）；柱体每秒跳一格是否看得出台阶（25 分钟的番茄应该看不出）；遮屏倒计时与顶边进度线每秒动一次；面板倒计时与柱体在同一刻变。

**X. 2026-11-28：柱体进度量化成 1% 台阶（100 步一根柱）** —— **已改，未实机验**

用户回执：1 秒的粒度有时还是太短，应当取「周期的 1%，最小 1 秒」；并且"一旦开始柱子就画上 1 虚拟像素的进度，这样到 99% 也就是满了"。

- **改法**：`barSpec.ts` 新增 `stepFill(v) = ceil(v × 100) / 100`，在 `clampSpec` 里替换 `clamp01`——那是所有柱（模块 spec、计时柱、占位柱）进渲染的唯一漏斗，挡在这儿下游不必各自节流。
- **三条要求由 ceil 自动给出**：`0 → 0`（未开始是空柱）、`(0,1%] → 1%`（开跑第一秒就长一格）、`(99%,1] → 100%`（99% 即满）。代价是柱恒比真值多不到 1%，最后 1% 的时间柱已满而面板数字没归零（25 分钟番茄是最后 14 秒）。
- **不用"加 1 px"**：那补固定 1 px，而 1% 的余量是 `0.01 × 柱长`，只有柱长 100 vpx 时才相等；柱拖到 200 vpx 后 99% 仍差 1 px 没满。比例台阶与柱长无关，40–970 vpx 都成立。
- **降频只降绘制**：`timer:tick`、面板读数、遮屏倒计时仍是 1Hz（到了点判定与秒级读数的命）。柱体另加一道「视觉指纹」——`BarView.rebuildColumns` 比对 `visualKeyOf`（整体序列化，剔掉每秒都变的 `revision`），指纹没变就不换数组引用，Vue 连 diff 都不做。于是 25 分钟的柱 14 次重算里只有 1 次真的重画。
- **踩过的坑**：`0.07 × 100 = 7.000000000000001`，不减 `1e-9` 会被 ceil 顶成 8%；`ceil(-1e-9)` 是 `-0`，所以 `0` 要单独返回。
- **文档**：ADR-003 §2.5（台阶按比例、向上取整、代价、与指纹节流）、ADR-004 §8（"降频只降绘制"）、术语表 `fill.value` 条目、`AGENTS.md` 铁律 20 的表述。
- **门**：`pnpm check` 绿、`pnpm build` 绿。**未启动应用**（用户要求：启动会拖垮 WorkBuddy）。
- **要验**：25 分钟的番茄每到 15 秒长一格；一开跑柱就有一格、不是空的；看得到柱满格时面板还剩约 14 秒（这是有意的）；一天的计时柱 14 分钟才动一次是否觉得"卡住了"。


**Y. 2026-11-28：遮屏改成每块屏一个窗口** —— **已落地，未实机验**

用户回执：护眼遮屏不该盖「虚拟屏」，应当主屏副屏各覆盖一个。

- **为什么虚拟屏不行**（ADR-017 §3.1）：虚拟屏是所有屏的外接矩形，不是屏幕。两块屏尺寸或高度不一致时（本机 1920×1080 + 1366×768、下沿不齐），倒计时居中那个点落在两块屏的缝上——数字被拆成两半；顶部进度线画在窗口 `top: 0`，只有最高那块屏看得到。混合 DPI 下还有一层：一个窗口只按一个 DPI 渲染，另一块屏的字糊。
- **改法**：新增 `services/mask_window.rs`。`cover_all` 读 `available_monitors()`，每块屏各建一个 `mask-N`（从 `tauri.conf.json` 的 `overlay` 那条**换 label** 建出来，窗口参数仍只有一处真相），各 `cover_topmost` 一次；序号 ≥ 屏数的窗口收起（拔过显示器不能留在原地继续盖）。位置每次露面都重算。
- **焦点只抢一块**：多块屏只能有一个前台，取 `GetCursorPos` 落在哪块矩形里。其余几块只是盖着；抢不到只记一行日志，不中断遮屏。
- **取色 / 框选不动**（仍是一个铺虚拟屏的 `overlay`）：选区要能跨屏拖动，跨窗口拖不了。
- **收尾统一在 `overlay_service::close_with`**：两套窗口一律都收（`SW_HIDE` 对已藏窗口是空操作），少一条"这次是谁"的分支。
- **预热**：`lib.rs` 的预热线程改成「6 秒建覆盖层 → 再 4 秒建每块屏的遮屏窗」。实测每个 WebView2 是几秒级，不预热就是"第一次遮屏先空一块屏、几秒后才有倒计时"。**代价：每块屏多一个 WebView2 及其内存。**
- **前端**：新增 `views/MaskView.vue`（只渲染 `MaskStage`），`App.vue` 按 `mask-` 前缀分流；`OverlayView` 摘掉遮屏分支与"Esc 对遮屏无效"那条判断（遮屏不再进这个窗口）；`capabilities` 加 `mask-*`。
- **门**：`pnpm check` 绿；`cargo test` 见下；`cargo check --all-targets` 零告警。
- **要验**：双屏同时被盖满、两块屏各自居中显示同一份倒计时、各自顶边都有进度线；点非光标所在那块屏的「提前结束」**一次点击就生效**（这是本轮唯一没把握的点：那块窗口不是前台，WebView2 可能吃掉第一次点击——若真需要点两下，再决定是给遮屏窗口换命中方式还是让按钮只在光标那块屏上出现）；拔掉一块显示器再遮屏，多出来的窗口不再盖着；屏序变化（改主副屏、换排列）后位置仍对准；`Ctrl+Alt+S` 与取色不受影响；启动到柱体可见的秒数有没有被多出来的 WebView2 拖长。

**Z. 2026-11-28：截图入路的 150 ms 固定等待，改成"看窗口真的不见了"** —— **已改，未实机验**

用户回执：截图已经比原来快，还想更快；问能不能保留缓存 webview 实例池。

- **先说结论**：池已经有了——`overlay_service::ensure` 有就复用，`close_with` 只 `hide_forced` 不销毁，`lib.rs` 启动 6 秒后主动预热一个。真正"每次建、每次销毁"的是贴图窗（`pin_service::spawn` 新建 → `close` 销毁），那属于另一件事，本轮不动。
- **改法**：`color_service::wait_hidden_frame` 原先固定 `sleep(150ms)` 再 `DwmFlush`。现在轮询 `IsWindowVisible`（柱体 / 面板 / 工具窗），都不可见就立刻 `DwmFlush`；`HIDE_DEADLINE = 150ms` 退化为**兜底上限**，超时照抓并记一行 error（产物可能带残影，比截图失败好）。新增判据函数 `Hidden::still_visible`。
- **为什么 150 ms 可以砍**：它原本是"关过渡动画"之外的第二重保险，而五处窗口（柱体 `lib.rs`、`panel_service`、`tool_service`、`overlay_service`、`pin_service`）现在都关过了；真正保证抓到"藏好之后那一帧"的一直是 `DwmFlush`。
- **为什么不是把 150 改小**：藏不是同步的——柱体走 raw `ShowWindow`，面板与工具窗走 Tauri 的 `hide()`（只是把命令投给主线程，返回时窗口还在）。固定小值仍是猜，只是换个猜错的概率；看可见性不是猜。
- **门**：`pnpm check` 绿、`cargo test` **105 通过**、`cargo check --all-targets` 零告警。
- **要验（实机）**：① 产物里没有自家残影——尤其"面板开着 + 深色页面"时按 `Ctrl+Alt+S`（那条最容易看出幽灵）；② 按 `Ctrl+Alt+S` 到压暗层出现的间隔明显缩短（改前这段含 150 ms 固定等待）；③ 开面板 → 截屏 → 截完面板要回来；④ 任务管理器里 CPU 没有因为 1 ms 轮询而升高（正常路径几跳就退出）。
- **顺带发现（未改，待定）**：`hide_overlays` 的名单只有柱体 / 面板 / `tool-color`，**不含 `pin-*`**——屏上已有贴图时再截屏，那张贴图会一起进新图。是有意（"看见什么截什么"）还是遗漏，得先定语义。

**AA. 2026-11-28：ULW 原生贴图探针（只量，不改产品代码）** —— **探针已跑，数字在手**

起因：截图已比原来快，讨论"贴图窗要不要从 WebView2 换成原生分层窗口"。换之前先量两件事——1 物理像素的线会不会被合成器糊掉、每次提交一张位图要多久。

- **探针**：`src-tauri/examples/probe_ulw.rs`，`cargo run --example probe_ulw [停留秒数]`。开一扇 320×220 的分层窗（置顶、不进任务栏、不抢焦点），画深底 + 贴边 1 px 品红框 + 内部一条 1 px 竖线，等 `DwmFlush` 之后**抓屏跨过线数像素**（沿着线数会全是品红，把自己骗了——第一版就这么错了一次）。
- **实测（本机 1920×1080 / DPI 96）**：
  - 左边框宽 **1 px**、上边框高 **1 px**、内部竖线宽 **1 px** —— 1 物理像素原样落屏，无放大、无抗锯齿；
  - `UpdateLayeredWindow` 首帧 **0.51 ms**，连续提交 **0.28 ms/帧**（0.27 MB 位图 ≈ **948 MB/s**，基本是内存带宽上限）；
  - 换算出结论：4K 整屏位图（33 MB）全量重传约 **35 ms/帧**（约 28 fps），但画笔只改一小块，用 `UpdateLayeredWindowIndirect` 的 `prcDirty` 只传脏区，代价与笔画面积成正比而不是与图面积成正比。
- **顺带确认的两件事**：`WS_EX_LAYERED` 窗**不吃子窗口**（按钮只能是位图上的像素，命中要自己算）；ULW 的位图必须 32 位、预乘 alpha、自上而下（`biHeight` 取负）。
- **依赖**：`Cargo.toml` 的 `windows-sys` 加了 `Win32_UI_HiDpi`（探针要 `SetProcessDpiAwarenessContext` / `GetDpiForWindow`，否则系统会把窗口位图整套放大，量到的"1 像素"不是屏上的像素）。这是 feature，不是新依赖；理由已写在 `Cargo.toml` 与 ADR-005 §1。
- **没做的事**：按钮/悬停态/拖动的原生化没写一行；探针不是产品代码，也没有被产品引用。
- **要验（需要你亲自跑一次）**：`cargo run --example probe_ulw 5`，看窗口在**你的桌面**上是什么样（1 px 品红框是否细如发丝、有没有糊边）。注意：从我这边的 shell 起的窗口不在你的交互桌面上——你的截屏里看不到它，所以"肉眼观感"这一步我测不了。

**AB. 2026-11-28：贴图"WebView2 vs 原生窗口"的速度实测** —— **数字在手，方案未定**

起因：AA 只证明了 ULW 能画准 1 px、提交很快，但没回答"比现在的 WebView2 到底快多少"。没有这个数，"要不要原生化"就只能靠感觉。

- **方法**：同一个进程、同一块屏、同一套判据。判据不是"`build()` 返回了"，而是**从屏幕 DC 上真的读到像素**（`GetPixel` 轮询，忙等；`IsWindowVisible` 只说明"被标记为显示"，不代表用户看得见）。两条路径都先关 `DWMWA_TRANSITIONS_FORCEDISABLED`——产品里所有窗口都关了，不关会多出一段淡入，比较就不公平。
- **实测（本机 1920×1080 / DPI 96，三轮取中位）**：
  - 手写 `CreateWindowExW`（普通窗，只建不显示）：**0.7–1.2 ms**；
  - ULW 分层窗 建→可见：建窗 **1.5 ms** + 提交 **0.6 ms** + show→可见 **32 ms** = **约 35 ms**；
  - WebView2 **热窗**（进程内已有环境，正是产品里贴图的真实场景）：`build()` **350–500 ms** + 页面加载 **500–600 ms** + show→可见 **33 ms** = **0.9–1.2 秒**；
  - WebView2 **冷窗**（进程内第一个）：`build()` **0.7–1.8 秒**，到页面就绪 **1.2–3.2 秒**。
- **怎么读这几个数**：show→可见那 **33 ms 是两条路径共有的基线**（`GetPixel` 读回要等 DWM 把画面拷回来，约两帧），不是某一方的成本。把它剔掉之后：**ULW 约 2 ms，WebView2 约 0.9–1.2 秒**——差 25–35 倍；只比"窗口本身出现"（不含页面内容）则差约 200 倍。
- **两个会改变结论的旁证**：① 热窗那 500–600 ms 页面加载是 **dev 模式**（Vue + HMR，未压缩），生产构建会更短，但那部分与"用不用 WebView"无关；② 冷窗的 0.7–1.8 秒正是启动时"4–6 秒才见柱"的结构性来源，与 Z 条那 150 ms 不是一个量级。
- **探针**：`src-tauri/examples/probe_pin_speed.rs`（留档）。**本机跑不起来**：链接进 WebView2 建窗代码后，example 的 exe 在 `main` 之前就 `STATUS_ENTRYPOINT_NOT_FOUND`（0xC0000139）；只链接 tauri 不建窗正常，同一个 crate 的 bin 也正常。要复现就把文件内容临时挂到 `src/`、由 `main` 用环境变量触发（`cargo build` 的 bin 能跑），量完删。
- **踩到的两个坑**：① WebView2 的 `build()` 必须从**非主线程**调——从 `on_page_load` 回调（主线程）里建下一个窗口会自己等自己，直接卡死；产品里 `pin_service::spawn` 靠 `spawn_blocking` 满足的是同一条。② 轮询用 `sleep(1ms)` 时，Windows 的定时器粒度可能是 15.6 ms，量到的"多久可见"里有一半是轮询粒度；改忙等后数字才稳。
- **顺带确认**：`tauri::window::WindowBuilder` 在 Tauri 2.12 里是 `pub(crate)`，只有开 `unstable` feature 才公开。所以"用 Tauri 官方 API 建无 webview 窗口"这条路**目前不成立**——真要走原生，只能手写 Win32（仓库里 `mask_window` 已经是这个写法）。
- **没做的事**：没有改一行产品代码；按钮/悬停/拖动的原生化、贴图池、柱体原生化都只是讨论。

**AC. 2026-11-28：贴图窗换成原生普通窗** —— **已实现，等实机看效果**

起因：AB 量出 WebView2 热窗到屏上有像素要 0.9–1.2 秒，其中建窗 350–500 ms、页面加载 500–600 ms；原生普通窗建窗 1 ms、画一帧不到 1 ms。贴图整窗不透明、直角、无外阴影，正好是普通窗能干的活。

- **新增** `src-tauri/src/services/pin_window.rs`：一张贴图一个线程（线程里建窗、跑消息泵、销毁即退出）。窗口 `WS_POPUP | WS_EX_TOPMOST | WS_EX_TOOLWINDOW`，客户区 = 图高 + 一条 24 CSS px 的工具栏（按显示器 DPI 换成物理像素）。
- **绘制**：先画到内存位图再一次 `BitBlt`（双缓冲）。图直接 `StretchDIBits`（`Capture` 是自下而上，`biHeight` 给正数——单独用纯 GDI 验证过方向）；工具栏底色/悬停/按下/分隔线/1 物理像素边框全部按 `PinView.vue` 的 token 换成 RGB；三个按钮是 GDI 线稿（复制/保存/关闭），字号与位置跟着栏高走。
- **交互**：`WM_NCHITTEST` 把按钮区给 `HTCLIENT`、其余整块给 `HTCAPTION`（拖动交给系统，位移与混合 DPI 不用自己算）；按钮按下/松开要同一个才算点击；`WM_MOUSELEAVE` 清悬停；Esc 关（点过之后窗口才在前台）；复制/保存放到后台线程，做完 `PostMessage` 回来显示"已复制/已保存"1.6 秒。
- **首帧**：不设窗口类背景刷、`WM_ERASEBKGND` 返回 1、**先画一帧再 `ShowWindow(SW_SHOWNOACTIVATE)`**；同时关 `DWMWA_TRANSITIONS_FORCEDISABLED`，避免淡入。
- **改**：`pin_service::spawn` 不再 `WebviewWindowBuilder`，改调 `pin_window::spawn`；建窗是毫秒级，`spawn_blocking` 那层必要性消失（调用点未改，仍能工作）。`close` 改为 `PostMessage(WM_CLOSE)`；`copy/save/image` 直接读共享的 `Capture`（`Arc`，不再复制一份 33 MB）。
- **保留**：`PinView.vue`、`pinService.ts`、`pin_image/pin_layout/pin_ready` 命令一行未删——原生窗口不加载页面，这些只是不再被走到；要回退回 WebView 版，把 `spawn` 换回去即可。
- **已知取舍**：GDI 线稿**没有抗锯齿**（`Polyline`/`Rectangle` 都是硬边），小图标不如 CSS 画得圆润；文字用 `Microsoft YaHei UI` + ClearType，只在不透明底上可用；小选区（宽 < 90 px）按钮按 `width/3` 收窄，否则会画到窗口外面。
- **要验（实机）**：① 首次显示闪不闪（`GetDC` 画在隐藏窗上，DWM 是否直接拿这个表面）；② 三个按钮的悬停/点击/Esc；③ 保存是否正常、提示是否出现；④ 拖动与跨屏（尤其 150% 缩放）；⑤ 图标与边框的观感能不能接受。

**AD. 2026-11-28：窗口池——所有 WebView2 窗口只在预热时创建** —— **已落地，`cargo test` 107 绿，等实机验手感**

起因是 O 里那条账：这台机器建一个 WebView2 窗口 4 秒级。面板、工具窗、覆盖层、每屏遮屏原先都是"第一次用到才建"，于是每一次首击都付这 4 秒，而第二次打开只要几十毫秒——因为窗口只是被 `hide()` 了。"首击慢、二击快"的差别不在加载，在**建不建窗**。

- **新增 `services/window_pool.rs`**：唯一的创建点与归还点。`Kind` 五种（`Bar` / `Panel` / `Overlay` / `Tool(label)` / `Mask(index)`），`Kind::label()` 是池认位的键。
- **`warm()`**：`setup` 末尾起一条 `window-warmer` 线程，柱窗已露面之后再等 1.5 秒，按「面板 → 工具窗 → 覆盖层 → 遮屏」顺序**串行**建满，每步隔 400 ms（同时建几个只会互相抢进程启动）。某一位失败只记一行，真正用到时 `acquire` 会补建。
- **`acquire()`**：查表交付；没有才建。同一个 label 被两条线程同时要时，用 `pending` 集合 + 48 ms 轮询让后来者等（上限 20 秒），不重复建。**不返回"是否新建"**：调用方真正关心的是页面挂没挂载，而建窗返回时页面往往还在加载——拿这个推页面状态会漏掉中间那一段。
- **`release()`**：只 `hide()`。Tauri 里一个 label 只有一个窗口，藏起来它自己就是那个空位——**不存在"再造一个补上"**，补位补的是"还没建的位"，由 `warm` 负责。
- **自动归还**：`attach_close_as_release` 把 `CloseRequested` 一律 `prevent_close()` + `hide()`。`×`、Alt+F4、系统菜单的关闭都走这一条；`tool_close`、面板失焦、遮屏收起本来就只 hide，等价于已经归还。柱窗不接（它没有关闭入口）。
- **各 service 只剩 `build()`**：`panel_service::build` / `tool_service::build` / `overlay_service::build` / `mask_window::build` 保留自己的窗口参数，池只调度、不认尺寸。遮屏的"建好先按这块屏摆一次"也还在 `mask_window::build` 里。
- **柱窗也走池**：`lib.rs` 用 `acquire(Kind::Bar)` 替代原来的 `window_config` + `from_config`，`window_config` 已删。柱窗仍在主线程、`manage` 之后建——那条顺序约束（O ①）没变。
- **`panel_request` 的判据换成"页面已就绪"**：`PanelState` 加 `page_ready`，由 `panel_request`（页面挂载时调一次）置位；只有它还 false 时才写补偿值。原先按"窗口是不是刚建的"判断会漏掉一个窗口：建窗返回时页面还在加载，预热刚建好那半秒里点一下，模块名照样丢。挂载之后事件能立即收到，再写只会留一个没人取的残值（ADR-006 已同步）。
- **删掉 `mask_window::prewarm`**：它原来自己按屏数建一遍，与 `warm` 重复；现在遮屏由 `Kind::Mask(i)` 统一预热。
- **代价（明账）**：常驻 6 个 WebView2（柱 + 面板 + 取色 + 覆盖层 + 每屏一个遮屏），每个都是独立 renderer 进程。空转很便宜——遮屏页 `view === null` 时不起节拍器、覆盖层只挂三个监听、工具窗只做一次度量——但内存是实打实的。窗口多的机器（3 屏 = 8 个）要盯一眼任务管理器。
- **要验（实机）**：① 冷启动到柱窗可见的时间没被预热拖长（预热在柱窗露面之后才开始，1.5 秒延时是留给首帧的）；② 第一次点柱体、第一次开取色、第一次取色/框选、第一次遮屏，都应"立刻出来"；③ 隐藏窗口的常驻内存与 CPU（任务管理器看 `msedgewebview2.exe` 进程数与总占用）；④ 面板连点两次（开/收）不闪、不重建；⑤ Alt+F4 关面板/工具窗后能再打开且状态还在。

**AE. 2026-11-28：柱体改为原生窗口（ADR-018）** —— **已落地，`cargo test` 125 绿、`pnpm check` 绿、零告警；四边几何、起点三角、拖动吸附已实机取样验证（见本节末尾）**

AD 之后启动路径上只剩一个"用户看得见的等待"：柱窗自己要等 WebView2 起来（4–6 秒）。柱体只需要画矩形、三角与断口，没有文字、没有输入法、没有滚动——它是这套应用里最该走原生的一条。

- **新增 `services/bar_window.rs`**：`CreateWindowExW(WS_POPUP, WS_EX_TOPMOST|TOOLWINDOW|NOACTIVATE)` + 一个专属线程跑消息泵，GDI 双缓冲（`CreateCompatibleDC` → `BitBlt`）。建窗 1 ms，首帧在同一毫秒里；**先画进窗口表面再 `ShowWindow(SW_SHOWNOACTIVATE)`**，不闪。
- **新增 `services/bar_service.rs`**：柱的输入（`BarFrame`）在这里算——设置（柱宽、刻度宽、缩放）+ 计时视图 + 计时板 → `Vec<BarColumn>` + 让位。`refresh(app)` 是唯一入口，任何会改外观的地方调一次；**拉，不推**。
- **新增 `models/bar.rs`**：`Tone` / `BarColumn` / `BAR_MODULES` / `step_fill`（1% 台阶向上取整，与前端同一条规则）/ `columns()` / `normalize()` / `lead_vpx()`。柱的声明从 `demoModules.ts` 搬过来——柱是 Rust 画的，柱有几条、多宽、数据从哪来只有 Rust 需要。
- **窗口不透明**：`WS_POPUP`、无 `WS_EX_LAYERED`。整窗用轨道色铺满（`--track-solid` `#1a1c20`），起点标记 = `max(tickWidth, 0.866 × 柱厚)` 且**恒留**——三角出现与消失都不动柱。原先"起点段透明 + 内侧一条实心刻度"的写法取消。
- **几何只有一处算**：`bar_service::rect_of(frame, screen, k, anchor)`。柱窗线程用它重排自己，**面板与工具窗的贴边也用它**——两处各算一套的话，改完缩放后面板会浮在空中。
  - 顺手修掉一个横向的偏差：`rect_with_lead` 原先在上/下边是往**右**加长，而柱的绘制以起点端为原点，等于把柱推出让位那几像素（竖向从底边量起，恰好没露出来）。现在四条边同一条规则：外扩一律朝起点那一侧。
- **输入**：左键 = 开/收面板（`panel_service::toggle`，按下后位移 < 3 px 才算点击）；右键 = 计时 `onToggle`（`timer_service::toggle`）；拖动 = `SetCapture` + 光标位移搬窗口，松手吸附并落盘（`SettingsStore::set_anchor` → `refresh`）。`WS_EX_NOACTIVATE` 直接保证"点它不抢前台"，`make_non_activating` / `bar_wndproc` 那套替换窗口过程的写法删掉。
- **刷新**：`WM_APP+1` 一条消息；窗口线程重算矩形、按**指纹**（边 + 刻度宽 + 缩放 + 每条柱的 `module/width/fill/tone/startable/strips`）决定要不要重画。25 分钟的番茄 14 秒指纹不变，那 14 次刷新只做一次比对。
- **删掉的东西**（前端整整一层）：`BarView.vue`、`BarRail.vue`、`barSpec.ts`、`types/bar.ts`、`types/anchor.ts`、`types/layout.ts`、`windowService.ts`；命令 `bar_set_layout` / `window_get_anchor` / `window_set_anchor` / `window_snap` / `window_pointer_down`；`commands/window.rs`、`commands/bar.rs`、`services/anchor_service.rs`、`models/layout.rs`（`BarLayout` 只剩被写没有读）；`demoModules.ts` 的 `bar` / `spec` / `buildColumns` / `runtimeSpec`，`bar.pin: 'last'` 换成 `listLast`（只剩"面板列表钉末位"一个用途）。
- **`tauri.conf.json` 里 `bar` 那条窗口声明删除**：原生窗不走 Tauri 的窗口配置。
- **窗口池的 `Kind::Bar` 删除**，`WARM_DELAY` 从 1500 ms 降到 300 ms（不再是"等 WebView2 露面"，只是别在启动那一下抢 CPU）。
- **代价（明账）**：柱体不再有 CSS——颜色在 `bar_window.rs` 里落了一份常数（`TRACK` / `FOCUS` / …），改色要两处一起改（tokens.css 是文档与来源，原生窗读不到 CSS 变量）。装饰层 `edge-strip` 的半透明白改成按底色预混成不透明值。
- **要验（实机）**：① 冷启动到柱体可见（预期 ≤ 200 ms）；② 四条边各看一遍，三角出现/消失时柱体**不位移**；③ `tickWidth` 2/4/6 × `uiScale` 0.6/1/1.8 × 150% DPI；④ 左键开/收、右键开跑/暂停/继续、拖动吸附、跨屏拖动；⑤ 悬停变亮、移开复原；⑥ 面板开着时点柱体不闪不重开；⑦ 任务管理器里**不再有柱窗的 WebView2 进程**，1Hz 空转 CPU 低于旧版（旧版透明窗每帧重合成，约 5%）。

**实机自测（2026-11-28，用户在顶边报告两处）**：把测试实例跑在独立目录（`tmp/run-top/`，避开单实例锁），用 `WindowFromPoint` + 逐像素取样量柱窗，用真实鼠标事件拖一次。

| 现象 | 原因 | 修法 | 验法 |
|---|---|---|---|
| 顶边两条柱一粗一细，而且**内容柱反而比兜底柱细** | `column_ranges` 直接 `reverse()` 结果数组：位置镜像对了，**宽度序列也跟着倒**，3 vpx 的计时柱配到 2 vpx 那条的厚度 | 先倒宽度序列再倒区间——位置镜像、宽度不镜像 | 顶边 119×7：兜底柱 3 px 贴屏幕边、计时柱 4 px 在内侧；底边对称；右边 7×119 同样 |
| 不跑计时时柱体**整条空白**（窗口在位、可见、可点，一格像素都没画） | 首帧在 `ShowWindow` 前画，没显示过的窗口表面不落地；之后那次 `WM_PAINT` 被指纹判成"和上次一样"跳过 | 显示后清 `painted`；`WM_APP+2` 重新露面时也清一次并重绘 | 冷启动后计时静止不动，柱体照样完整出现 |
| 拖动时被任务栏挡住、松手却跳到屏幕边缘 | 拖动按 `rcWork` 夹、吸附按 `rcMonitor` 算，两套坐标系 | 拖动改按桌面（`EnumDisplayMonitors` 的包围盒）夹 | 拖动实测：光标拖到 y=1075（任务栏那条），窗口 y 到 1071、底边 1078，松手吸附到底边 `y=1073`，中间没有跳 |
| 起点三角外面一圈 1px 黑边，顶尖还多啃柱体 1 px | `Polygon` 用当前画笔勾边，默认画笔是黑的；尖落在 `marker` 而不是 `marker−1` | 同色画笔；尖落到 `marker−1` | 顶边起点区 0 个黑色像素，三角正好 6 px = 让位段 |

顺带记一笔（未改）：**兜底柱宽是"显示器 + 边"各存一份**（ADR-011 §3），默认 2 vpx。用户在底边设过 3，拖到顶边就回到默认 2——所以顶边"两条柱不一样粗"里还有 1 px 是设置本身。要不要改成全局一份，等用户拍板。


**AF. 2026-11-28：取色时指针不是吸管（Chromium 不认 SVG 光标）** —— **已改，`pnpm check` 绿、`cargo test` 125 绿、零告警；等实机看指针**

用户报的现象：进了取色、指针仍是十字，看不到吸管。

- **原因**：`cursor: url(cursor-pick.svg)` 交给 WebView2，**Chromium 不把 SVG 当光标解码**，`url()` 静默失败，直接退到后面的备用关键字 `crosshair`。SVG 里 `width/height/viewBox` 都齐，问题不在缺尺寸，在格式——所以控制台也什么都不报。
- **修法**：同一份矢量图栅格化成 32×32 透明 PNG（`src/assets/cursor-pick.png`），CSS 引用 PNG + 热点 `1 1`。
  - 生成写成脚本：`scripts/make-cursor.mjs`，`pnpm make-cursor`。SVG 从此只是素材，头注释里写清两份不要手改。
  - CSS 从内联 `:style` 挪回 `.is-pick`（`OverlayView.vue`），和框选的 `.is-shot` 放一处；脚本 import 一并删掉。
  - `url('…png?no-inline')`：1.1 KB 的图默认会被 Vite 内联成 base64，这里留真实文件地址，出问题能直接打开看。
  - 顺手去掉 ADR 里那句「32 与 48 两份 `image-set`」——多一份图就多一个要对齐的热点，光标最终由系统画。ADR-017 §4.1、ADR-015 §3 已同步。
- **要验（实机）**：取色时指针是尖端朝左上的吸管；把尖端压在纯色块的边界上看取到的颜色 —— 热点 `1 1` 只要差 1 px，取的就是隔壁那格。

**AG. 2026-11-28：贴图批注（ADR-019）** —— **已落地，双绿；用户实机回执：批注可用（后续见 §AH）**

用户回执：截图要有二次加工——画笔、矩形、椭圆、箭头这类表达含义的，含撤销与恢复。

- **落点在贴图窗口**，不在框选覆盖层：框选期间屏上是活的、交出去的是露面前那一帧（ADR-015 §4），活屏上画不出"落在图上的笔迹"。批注整个活在 `pin_window` 的窗口线程里，**零命令、零事件**，ADR-006 不动。
- **新增 `services/annotation.rs`**：纯逻辑（`Tool` / `Ink` / `Shape` / `History`）+ 一份 GDI 画形状。**预览与导出共用同一条 `draw`**——两处各画一套就会画出两种批注。`composite` 用 `CreateDIBSection` 拷底图再画形状，返回新 `Capture`；没有批注时原样拷底图，复制 / 保存两条去向与旧版逐字节相同。
- **交互**（ADR-019 §2）：没选工具 = 图区整块拖动把手（原行为）；选了工具图区变画布，拖窗口只走标题栏，再点当前工具或 Esc 收起。**Esc 三段语义**：正在画 → 丢一笔；选了工具 → 收起；都没有 → 关窗。右键丢草稿；被别的窗口抢走鼠标捕获（`WM_CAPTURECHANGED` 且 lParam 非空）也作废——`ReleaseCapture` 自己触发的那条 lParam 为空，不算。Ctrl+Z / Ctrl+Y 与按钮等价。误触（< 3 物理像素）不成形；拖出窗口的坐标夹回图内；画笔单点 = 圆点。
- **标题栏左簇**：4 工具(30) + 3 色块(22，红 `#F53F3F` / 蓝 `#1677FF` / 绿 `#00B42A`) + 撤销恢复(30)，共 246 CSS px；右簇复制 / 保存 / 关闭原样。**图宽 < 396 CSS px 整簇不出现**——那张贴图没有批注，行为与旧版完全一致。当前工具与当前色有选中底色，撤销 / 恢复不可用时图标置灰。
- **矢量 + 撤销栈**：形状不落像素，撤销 = 出栈、恢复 = 入栈，**画新一笔清空恢复区**。笔粗 3 物理像素、圆头圆角（`ExtCreatePen` 几何笔）；矩形椭圆空心；箭头翼长 4 × 笔粗、夹角 25°（`Shape::arrow_wings`）。绘制前 `IntersectClipRect` 裁进图区，笔画漫不到栏上。
- **测试**：annotation 新增 7 条（成形判定 / 角点归一化 / 箭头翼几何 / 撤销恢复栈 / 合成上色且保底图 / 无批注原样拷）。`cargo test` **134 passed**、零告警；`pnpm check` 绿。
- **要验（实机）**：左簇按钮在 24 CSS px 栏高里的可点性；四种工具各画一笔、三种颜色都试；撤销 / 恢复的置灰与点亮；复制 / 保存出的图**带批注**、撤到空时导出是原图；Esc 三段语义各试一遍；窄选区（< 396 CSS px）整簇不出现、行为与旧版相同；框选与 `Ctrl+Alt+S` 两条入口不受影响；`PinView.vue` 回退路径没有批注（知道即可）。

**AH. 2026-11-28：贴图「保存」走系统另存为对话框（ADR-019 §5 修订）** —— **已落地，双绿，等实机验**

用户回执：批注可用（§AG），把「保存」补成弹系统对话框选存文件的位置。

- **行为**：点「保存」先弹系统「另存为」（`GetSaveFileNameW`，comdlg32），起点 `图片\Prismbar`、默认名 `截屏-<本地时间>.png`；确认路径后后台线程合成批注并落盘，**取消则什么都不发生**。覆盖已有文件系统先问（`OFN_OVERWRITEPROMPT`）；只敲文件名时补 `.png`。
- **不再自动存盘**：贴图「保存」原先默默写 `图片\Prismbar\截屏-*.png`，被对话框取代；工具箱截屏的两条去向（剪贴板 + 自动存 PNG，ADR-015 §4）不变。
- **结构**：`color_service` 把「编码 + 落盘」抽成 `save_png_at(capture, path)`，自动存盘与另存为共用一条路；默认目录 / 默认文件名抽成 `default_save_dir` / `suggested_file_name`。对话框在贴图窗口线程里开（模态、属主是贴图窗，消息循环归它代跑，窗口不卡），合成与编码仍在后台线程。
- **依赖**：`windows-sys` 加 `Win32_UI_Controls_Dialogs` feature（只为 `GetSaveFileNameW`）。
- **测试**：`cargo test` **134 passed**、零告警；`pnpm check` 绿。
- **要验（实机）**：保存弹窗、换目录改文件名、取消后无提示；覆盖同名文件系统弹确认；保存出的 PNG **含批注**；工具箱截屏（`Ctrl+Alt+S` 与框选）仍是自动进剪贴板 + 自动存盘，不受影响。

**AI. 2026-11-28：快捷键并入框选 + 快捷键可改可取消 + 面板重开不切页** —— **已落地，双绿，等实机验**

三件事一起定，先改文档再改代码。文档落点：ADR-002 §2.3、ADR-006（注块 / §2 / §4）、ADR-007 §2、ADR-015 §2/§4/§7、ADR-017 §6、ADR-019 §1、GLOSSARY、readme。

1. **整屏截屏删除，`Ctrl+Alt+S` 并入框选**（ADR-015 §4）：快捷键线程改调 `overlay_service::begin(Mode::Shot)`，与工具箱的「截屏」卡片同一个入口、同一份产物（贴图）。删掉：`color_service::screenshot` / `deliver` / `capture_virtual_screen` / `ShotView` / `SHOT_TAKEN` 事件 / `save_png` 的 `-选区` 后缀；前端 `ShotResult` 与 ToolsPage 的 `shot:taken` 监听一并删。顺带解决已知偏差「遮屏期间按 `Ctrl+Alt+S` 会截到遮屏」——`begin` 的互斥直接拒绝（用户表现是"按了没动静"，日志里一行「正在遮屏」）。
2. **快捷键可改可取消**（ADR-007 §2 新键 `hotkey.shot`；ADR-006 新命令 `shot_hotkey_set`）：组合 = 修饰键位 + Win32 虚拟键码（新 `models/hotkey.rs` 的 `HotkeyCombo`），归一化要求 Ctrl、Alt 或 Win 至少一个修饰键——没有修饰键的全局热键会吞掉普通打字。**键缺失 = 默认 `Ctrl+Alt+S`**（老存档行为不变），`null` = 用户取消，两者分得开（同 `guard_width` 的 0 与"没设过"）。快捷键线程支持重注册：`PostThreadMessageW(WM_APP+1)` 唤醒、线程自己 `UnregisterHotKey` 后按存档重注（`RegisterHotKey` 必须由收 `WM_HOTKEY` 的线程自己调）；命令改组合后等线程回执（共享状态的 revision 前进）再返回，前端拿到的就是最终注册结果。设置入口在「我的 → 应用设置」新增「截屏快捷键」一行（`shot-hotkey` kind）：点「更改」后下一个按键就是新组合（`event.keyCode` 即 VK 码），Esc 退出捕获且不改值、也不收面板，「不使用」= 取消。
3. **面板重开不切页**（ADR-002 §2.3 规则 3 修订，取代「点哪条开哪个」；用户拍板：柱体太小不好点）：柱体左键点哪里都算"打开面板"，重开恒停在用户上次离开的那一页；切模块走切换条。连带的整条补偿机制删掉：`panel_request` 命令、`panel:module` 事件、`PanelState`、`take_request`、`PANEL_MODULE`；`panel_toggle` 与 `panel_service::toggle` 去掉 module 参数，柱窗 `on_click` 不再命中具体柱（右键顺延给计时柱不变）；前端删 `takePanelRequest` 与 `panel:module` 监听、`togglePanel` 去参。

**门**：`pnpm check` 绿；`cargo test` **138 passed**（新增 `models/hotkey.rs` 三条、`hotkey.shot` 存取一条）、零告警。

**要验（实机）**：① `Ctrl+Alt+S` 拉起的是压暗层框选、截完出贴图，工具箱卡片行为不变；遮屏进行中按快捷键屏上无动静。② 应用设置页改组合：按下新组合立即生效（旧的失效）、重启后仍生效（落盘）；「不使用」后按原组合无反应、工具箱页那行写「未设置」；组合被占用时写「按不响」。③ 捕获态下按纯字母键出「要有修饰键」提示，Esc 只退出捕获、面板不收。④ 柱体四条边各点一下（含兜底柱）：都只开面板；上次停在哪一页，重开就是哪一页；切模块走切换条。⑤ 工具箱页快捷键一行与实际状态一致（改完组合回来重新打开面板后读到新值——页面是 v-if 挂载的，每次进页重读）。

**AJ. 2026-11-28：中英双语（ADR-020）** —— **已落地，双绿，等实机验**

用户要求：加英文版、应用设置里可切换、默认跟系统语言、readme 也出英文版。**这一步把 V0.1 收口**（用户原话"这样这个项目算是达到了一个阶段了"）。

- **只做两种语言，一个值**：`zh` / `en`，不做 `zh-Hans` / `en-US` 这种区域细分——本产品没有需要按地区变的文案（日期格式由语言给，不跟区域设置拉）。
- **默认跟系统，且探测结果不写盘**：`app.lang` 缺失 = 跟随系统（`GetUserDefaultUILanguage` 低 10 位 == `LANG_CHINESE`）；用户选过之后才落盘、从此不再跟系统变。`null` 与"选过 zh"必须分得开（同 `guard_width` 的 0 与"没设过"，ADR-007 §2）。
- **存档是唯一真相**：`lib.rs` 在建任何窗口、做单实例检查之前先 `read_language(dir)`（新增的无副作用入口，那时 `SettingsStore` 还没建），`setup` 里 `SettingsStore::load` 之后再以存档为准补一次。
- **前端一份扁平词典**：`src/i18n/{zh,en}.ts`（各 207 键）+ `t(key, vars)`，占位符 `{0}` / `{name}` 正则替换，不引 ICU MessageFormat；英文句式一律改写成不依赖单复数的说法（`Done ({n})` 而不是 `{n} task(s)`）。缺键回退中文并打 error；开发构建启动时比对两套键集合，缺一条一条 error（构建期规矩，不让用户付启动时间）。
- **`locale` 是 `ref`，`t()` 每次读它**：渲染里调 `t()` 的组件自动重画，**不重开窗口**。`main.ts` 在第一次渲染**之前**把语言定下来（否则会闪一帧中文），随后监听 `app:language-changed`。
- **原生层不建键表**：柱体 / 贴图 / 遮屏三个窗口的标题、贴图的四个回执、遮屏的两条拒绝理由，都用 `i18n::text("中文", "English")` 就近给——不足二十条，键表只会让人两边翻。文案在窗口**创建时**定，中途换语言要重开窗口才变（这三个窗口本来就是用完即走）。
- **格式跟语言**：`12 分 30 秒` ↔ `12m 30s`、`2026年11月22日 19:40:12` ↔ `Nov 22, 2026 19:40:12`、`11月24日 08:41` ↔ `Nov 24, 08:41`。月份缩写进词典（`format.months.short`），因为"Jan / 1月"也是要翻译的东西。
- **数据表不拆键**：26 个世界名色的名字与出处中英并列写在条目上（`name` / `en` / `note` / `noteEn`），出口是 `colorName` / `colorNote` / `groupTitle` 三个按 `locale` 挑一个的函数——拆成 78 条只在取色窗出现的词典键不值当（同 §3.2 的理由）。
- **语言名不翻译**：设置页两个选项写「中文」/「English」（`LANG_NAMES`），把 English 翻成「英语」正是这一位要避免的事。
- **不译清单**（ADR-020 §6）：`console.error` 日志、内部错误文案、`docs/*`、`AGENTS.md`、`TODO.md`、代码注释、截图里的字。`docs/` 全部仍是中文。
- **Rust 侧**：新 `models/lang.rs`（枚举 + `tag` / `parse`，纯数据，模型层不反向依赖服务层）、新 `services/i18n.rs`（`system()` / `current()` / `set()` / `text()`，状态是 `AtomicU8`）、`settings_service` 的 `read_language` / `language` / `set_language`、两条命令 `app_get_language` / `app_set_language`、事件 `app:language-changed`；`models/hotkey.rs` 的 `label()` 收语言参数（小键盘那段 `Num1` ↔ `数字键盘1`）；`windows-sys` 加 `Win32_Globalization`。
- **前端逐文件接线**：`PanelView`（含新增的 `lang` 设置行）、`demoModules`（`name`/`summary`/`label`/`note`/`template` 全改成 `*Key`——那张表在模块加载时求值一次，存句子切语言不会变）、`toolCatalog`（同上）、`famousColors`、`TodoPage` / `ClockPage` / `CalcPage` / `ToolsPage` / `ToolColorView` / `OverlayView` / `MaskStage` / `PinView` / `ToolShell`、`format.ts`、`timerService`（`PHASE_LABEL` 常量表 → `phaseLabel()` 函数）、`clockService`（`CLOCK_UNITS` → `clockUnits()` + `clockUnitLabel()`）、`calcService`（六条错误文案）。接线后全仓复查：`src/` 里除词典、名色数据表、`LANG_NAMES` 与注释外，**没有一处中文**。
- **快捷键标签要重读**：`HotkeyCombo::label` 里带语言（`Ctrl+Num1` ↔ `Ctrl+数字键盘1`），那是 Rust 在命令出口按**当时**语言拼好的字符串，前端 `t()` 换不到它。所以面板与工具箱页都多订阅一条 `app:language-changed`，收到后重跑 `refreshHotkey()`（`getShotHotkey` 一次），设置页那行与工具箱那句才是新语言的键名。
- **文档联动**：新 `docs/ADR-020-多语言.md`；ADR-002 §2.5（设置页分组真实顺序）、ADR-005（依赖表补 `GetUserDefaultUILanguage`）、ADR-006（两条命令 + 一个事件）、ADR-007 §2（`app.lang`）、ADR-010 §4（面向用户文案一律走 `t()`）、GLOSSARY §8/§9、`AGENTS.md` 铁律 21。
- **readme**：新增 `readme.en.md` 全文英文版，两份顶部语言互链；「底座」那条加了「中英双语」。

**门**：`pnpm check` 绿；`pnpm build` 绿（74 modules）；`cargo check --all-targets` 零告警；`cargo test` **143 passed**（新增 `models/lang.rs` 两条、`services/i18n.rs` 两条、`settings_service` 一条）。

**要验（实机）**：① 中文系统首次启动（删掉 `prismbar.json` 里的 `app.lang`）界面是中文；英文系统 / 系统语言改成英文后启动是英文。② 「我的 → 应用设置 → 语言」切到 English：面板当场换字、不闪不重开；柱体 / 贴图 / 遮屏窗口**要重开才变**（已知，见上）。③ 切完关掉应用再开，仍是英文（`app.lang` 已落盘）；把 `app.lang` 改成 `"klingon"` 再启动 → 不崩，回落到系统语言。④ 英文界面下检查：番茄钟设置页那句内嵌数字的话（`Every {0} …` 的语序与内联框位置）、计时卡片的 `Due Nov 22, 08:41 · period 25m`、计算器 `1/3` 的 `≈` 与 "rounded to 20 decimal places"、名色 26 条的英文名与出处、遮屏英文三句、贴图复制/保存的回执。⑤ 25 分钟番茄钟在英文下柱体满格转红、遮屏出现时英文排版不溢出。

**AK. 2026-11-29：英文下放不下（面板加宽 + 卡片几何）** —— **已落地，双绿，等实机验**

用户实机看到两处：英文界面**面板底下有横向滚动条**、**换语言后工具箱卡片自己变大了**。量出来的数（无头 Chrome 按真实 CSS 摆 360 vpx）：

| 元素 | 需要 | 360 可用 | 结论 |
|---|---|---|---|
| 切换条六项 | 370 | 358 | 横滚，`More` 半截被切 |
| `.body` 内容 | 444 | 358 | 三列各被顶到 140 |

- **面板宽度 360 → 420**（`panel_service::PANEL_W_VPX`）：按"最长的那种语言"定一次，**不随语言变**——两套宽度要在换语言那一刻改窗宽再重摆位置，只为省中文几十像素行尾留白，不值当。420 下切换条余 48 vpx，中文只是行宽更松（ADR-011 §2.7、ADR-020 §5）。
- **卡片变大的真因是 `aspect-ratio: 1`**：英文说明折行后内容比宽度更高，等比约束**反过来把宽度顶大**（三张各 140，一列 432）。`aspect-ratio` 去掉、`min-width: 0` 补上——宽恒等于列宽。
- **卡片再压到一行（用户看着 420 的版面提的第二条）**：方块本身就太大，说明不该占版面。现在一张卡片**只有名字**（`min-height: 30 vpx`，居中），说明挪进 `title`——鼠标悬浮才出来；不能用的工具在名字后缀「待做」，状态仍用字说，不靠颜色。`.tile-summary` / `↗` 一并删掉。420 下三张卡片 127×32，`Screen recording` 一行放得下（12 vpx 600 量得 100，可用 109）；360 下它会折两行，但那已经不是现在的宽度了。
- **列宽 `1fr` → `minmax(0, 1fr)`**：`1fr` 等于 `minmax(auto, 1fr)`，会被 `Screenshot`、`Eyedropper` 这类长词的最小内容宽度顶开；卡片名与说明另加 `overflow-wrap: anywhere`（连最小内容宽度一起算）。
- 顺手：面板窗口标题也走 `i18n::text("彩虹柱", "Prismbar")`（原先唯一的裸中文标题）。
- **文档联动**：ADR-011 §2.7（宽度取值与"为什么不随语言变"，含 370 的实测）、ADR-015 §2（卡片几何与两个坑）、ADR-020 §5（版面不跟语言变，变的是行数与高度）、GLOSSARY「卡片」词条（方块 → 三列等高）。

**门**：`pnpm check` 绿；`pnpm build` 绿；`cargo check --all-targets` 零告警；`cargo test` **143 passed**。宽度与卡片几何用无头 Chrome 按真实 CSS 复测：420 下 `tabs 418/418`、`body 418/418`、三张卡片 127×32 且名字不折行。

**要验（实机）**：① 英文界面下切换条六项全在一行、底部没有横向滚动条；我的页那两条注解折两行。② 工具箱三张卡片是一行名字、中文 / 英文都等宽等高；鼠标停上去出说明（Windows 原生 tooltip，约半秒）；英文的 `Screen recording` 不折行。③ 「设置页」里英文的长注解（`Below 0.8 the bars get close to 1 physical pixel…`）不与控件抢行。④ 面板贴着柱体、四边切换（左/右/上/下）时 420 宽仍不出屏（`PANEL_MAX_RATIO` 仍在兜）。⑤ 中文界面看起来只是行宽变松，没有别的回退。**Rust 改了常量，要重启应用才生效**（`pnpm tauri dev` 会自动重建）。⑥ `screenshot/` 里的面板截图还是 360 + 方块卡片那一版，验完要重截（readme 两份都在用）。

## 三、已知偏差与硬限制

| 项 | 现状 | 说明 |
|---|---|---|
| 拖动激活 | 拖动与几何变更都用 `SetWindowPos(SWP_NOACTIVATE)` | 换回 Tauri 的 `set_position` 会把焦点抢走 |
| 3px 阈值只有一处 | `bar_window::DRAG_THRESHOLD_SQ`（3 px 见方） | 柱体是原生窗后，判点击与判搬窗口都在那一个 `WM_LBUTTONUP` 里 |
| 模块注册表 | `demoModules.ts` 五个模块（`timer` / `todo` / `clock` / `calc` / `prefs`） | 没有插件与清单：加功能就在 `MODULES` 里加一条（ADR-002）；不是每个模块都有柱 |
| 「我的」可排序 | 拖三道杠把手，存 `modules.order` | 只影响切换条与列表；柱按声明序，两者解耦（ADR-002 §2.4） |
| 没有设置页的行整行不可点 | `disabled` | 与 ADR-002 §2.4 一致：没有设置页就没有 `›` |
| 兜底宽度只有当前边能改 | 存储按「屏幕 × 边」，UI 只编辑当前边 | V0.1 单屏，够用；多屏时再决定要不要在设置页选边 |
| 开机启动只在 release 可用 | `cfg!(debug_assertions)` 判定 | dev 的 exe 在 `target/debug`，写进注册表会留下一个失效启动项 |
| 置顶挡不住独占全屏与 UAC | 重申只解决"被另一个 TOPMOST 抢到上面" | 无边框全屏的游戏/播放器**会被柱体盖住**，这是"始终可见"的代价 |
| 面板不随缩放缩小 | `k_panel = max(uiScale, 1) × dpr` | 设计如此：面板是文字，0.6 时字号只剩 7.2 CSS px |
| 覆盖层窗口只按一个 DPI 渲染 | `scale_factor()` 读的是窗口当前所在那块屏 | 取色与框选的坐标不来自 DOM，只有 1px 边框粗细会差一点（ADR-017 §3）；遮屏不受影响——它每块屏一个窗口（§3.1） |
| hover 提亮 | `bar_window::tone_color` 按 1.2 乘每个通道 | 原先靠 CSS `filter: brightness(1.2)`；原生窗里自己算，等价 |
| `settings_get` / `settings_set` 未实现 | 通用键值命令还是空 | 现有设置都走专用命令（`ui_*` / `app_*` / `timer_*`），等 SQLite 落地再统一 |
| 没有 Session 记录 | `currentSessionId` 恒为 null，不进 `focus_sessions` | 统计（M6）与"每轮都留痕"都要它；SQLite 三表落地时补 |
| `timer:completed` 事件暂不发 | 阶段切换只发 state-changed + phase-changed | 它属于统计口径（M6），那时与 `focus_sessions` 一起接 |
| 运行页由宿主内渲染 | `runPage.kind` 为 `timer` / `todo` / `clock` / `calc`；番茄钟模板在 `PanelView.vue`，另三页在 `components/panel/` | 宿主只认 `kind` 不认 id；加页面 = 加一个 `kind` 分支 + 一个组件 |
| 待办与计时还在 `prismbar.json` | `todo.board` / `clock.board` 两个键，整份 JSON 覆盖写 | M2 建库时搬进 `todos` / `clocks` 表，键名不变（ADR-007 §3）；现在建表等于替还没定的统计口径先定形状 |
| 设置页的配置由宿主代读代写 | `ModuleSettingsPage.config` 是宿主内的两个函数（`getTimerConfig` / `updateTimerConfig`） | 只有内置模块，直接调 `timer_*` 命令；`items` 声明与这两个函数分开，以后换实现不动声明 |
| 吃掉屏幕边缘 2 vpx | 主动接受，可关 | 兜底宽度可设到 0（那条柱直接不画）；位置选择交给用户 |

## 四、未决

1. 并列上限 4 条是否合适？取决于真实模块数。
2. `length` 默认 90 vpx 是否偏短？需要真实用一轮。
3. `ui.scale` 与 `length` 两个旋钮都能改变视觉大小，用户可能觉得重复。是否把 `length` 收进"柱体"设置、`ui.scale` 收进"外观"设置？
4. ~~要不要加**单实例保护**？~~ **已做**（ADR-016，2026-11-26）：`prismbar.lock` 独占句柄，第二个实例只提示。
5. 横向贴边（上/下边）时，点中位置容易落在最外那条柱上。合并成应用设置后"点开设置"不再算意外，但"想点番茄钟却开了设置"仍是真风险，等真实用一轮看要不要把它从命中里排掉。
6. 置顶重申要不要给"全屏时让位"的反向偏好？它需要全屏检测（SetWinEventHook 不够，要判前台窗口是否覆盖整块屏），属 M4 的范围。

## 五、文档欠账

1. `docs/彩虹柱 V0.1 技术方案与开源拆解.md` 是初版基线，部分内容已被 ADR 取代；只做"冲突时以 ADR 为准"的声明，不回头重写全文。
2. 每个 ADR 里的"未决"小节在决定后要并入正文，不留悬空条目。
3. `GLOSSARY-术语表.md` 还有三处落后于代码，与本轮无关，单独清：§2「间隙 `gap`」（柱间已无缝隙）、§4「浮动 / 离边距离 `inset`」（字段已从 `WindowAnchor` 删除）、§5「厚度 = `Σ barWidth + gap × (柱数 − 1)`」（现为 `Σ barWidth`）。
