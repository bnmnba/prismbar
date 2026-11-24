# TODO.md

> 唯一的待办与进度清单。做完的删掉，不留"已完成"堆积。
> 规则在 `AGENTS.md`，名词在 `docs/GLOSSARY-术语表.md`，验收标准在 `docs/ADR-008-里程碑与验收标准.md`。

## 一、当前状态

| 项 | 值 |
|---|---|
| 阶段 | **M2 计时状态机已跑通**（七个命令 + 1Hz 调度 + 运行页真数据 + 柱体接真实进度）；遮屏（M4 的护眼提醒）已落地；**面板五页：番茄钟 / 待办 / 计时 / 计算器 / 我的（ADR-013 / ADR-014）**；剩下 SQLite 三表与 Session 记录 |
| 环境 | node v24.13.0 · pnpm 10.28.2（均在 `D:\app\node-v24.13.0-win-x64`） · Rust 1.100 stable-msvc · WebView2 157 |
| 校验 | `pnpm exec vue-tsc --noEmit`、`cargo test`（**81 passed**）、零编译告警均通过；release exe 已重建（2026-11-24 21:27，含小数周期（回填精度修正）与计算器页）；**K 项（柱体厚度失配）与 L 项（配置目录便携优先）尚未进该 exe**，要出包得再跑一次 `pnpm tauri build --no-bundle` |
| 未验 | M2 状态机的实机链路（右键暂停/继续、到点自动切阶段、运行页每秒刷新、重启后接着走、**暂停中杀进程再启动仍停在暂停且剩余不变**）；番茄钟四个输入框的实机手感（夹取回填、空框还原、回车提交、句子里的内联框对齐）；兜底宽度调到 0 后那条柱消失、且应用设置仍能从「我的」进；设置页三项步进的实机手感；开机启动（只有 release 可用）；置顶重申（要另一个 TOPMOST 窗口压上来才触发；压完之后放着不管，0.5 秒内应自己回到上面；开始菜单/通知中心展开时柱体没被兜底顶到其上方，若被顶上去就在 `is_covered` 里排除 shell 弹层）；150% + uiScale 1.8 时面板停在屏幕内；改缩放后柱窗口矩形跟着变；`×` 与 Esc 收起；**本轮三处（跑着改番茄钟时长后「已过」照常上涨、暂停再继续后总长不变；点最外那条柱回到上次那一页、点内容柱才切模块；正计时填上柱上限后能上柱、到上限柱体满格转红）**；**计算器页（键盘直接敲、`=` 之后按字符开新算式、`1/3` 的 `≈` 与 20 位说明、40 位以上结果在结果行里滚动而不是顶走按键、缩放下键位手感）** |
| 运行方式 | `pnpm tauri dev`（会自己起 Vite）。**不要**只跑 `pnpm run dev`——那只起前端，没有桌面外壳 |
| 直接打开 | `pnpm tauri build --no-bundle` → `src-tauri/target/release/prismbar.exe`（单文件，双击即开）。冷启动到柱窗可见实测 266 / 286 ms；首启 469 ms（Defender 扫新 exe），再往后是文件缓存命中。首次启动在 **exe 旁边**生成 `settings.json`（便携态，ADR-005 §5）：拷 exe + 这个文件到别的机器就是整套配置 |

## 一之二、本轮交接（新会话先读这段）

本轮两件事，均双绿、**尚未提交**：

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

- **`timer.config` 整份一个键**存在 `settings.json`（ADR-004 §4）。M2 建库时原样搬进 `settings` 表，键名不变。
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
- **要验**：把现有 appdata 那份临时改名 → 启动应在 exe 旁边生成 `settings.json`；再启动一次不报错；拷 exe + 存档到别的目录启动，读到的应是同一份配置。

## 二、可立即推进

1. **M2 剩下的持久化**（ADR-007）：**配置块与状态机都已完成**（七个 `timer_*` 命令 + `timer.config` / `timer.state` / `timer.today` 三个键）。剩下 SQLite 三表、`focus_sessions` 落每条 Session、`currentSessionId`、ADR-004 §10 的 7 项恢复测试（休眠 / 杀进程 / 改系统时间 / 跨天）。
   `timer.state` 与 `timer.today` 进库时键名不变，前端不用动。`todo.board` / `clock.board` 两个键同批搬（ADR-013 §4）。
2. **装饰层 `frame`**：`edge-strip` 已随细条做完，`frame` 等真有模块需要时再实现。
3. **应用设置还差的两项**（ADR-002 §2.5 暂不列）：打开数据目录（要 `opener` 能力）、恢复默认（只在真有人要求时加，它会一键抹掉调好的兜底宽度）。
4. **`PanelView.vue` 拆分（1311 行）**：一个文件里塞了运行页 / 设置页 / 我的页 + 表单引擎 + 步进器 + 模板字符串解析 + 键盘处理。按页拆成三个 SFC + 一个 `usePanel` composable；`templateParts` / `inlineKey` 抽到 `modules/host/`。这是 JS 侧该承担的复杂度，拆完 Rust 一行不动（ADR-005 §4）。

## 三、已知偏差与硬限制

| 项 | 现状 | 说明 |
|---|---|---|
| 拖动激活 | 拖动与几何变更都用 `SetWindowPos(SWP_NOACTIVATE)` | 换回 Tauri 的 `set_position` 会把焦点抢走 |
| 两处 3px 阈值 | 前端判点击、Rust 判是否搬窗口 | 同一口径写了两遍，改阈值时两处一起改 |
| 模块注册表 | `demoModules.ts` 五个模块（`timer` / `todo` / `clock` / `calc` / `prefs`） | 没有插件与清单：加功能就在 `MODULES` 里加一条（ADR-002）；不是每个模块都有柱 |
| 「我的」没有管理动作 | 不做（ADR-002 §2.4） | 没有插件就没有"我装了什么"；行结构与 `›` 已定稿 |
| 没有设置页的行整行不可点 | `disabled` | 与 ADR-002 §2.4 一致：没有设置页就没有 `›` |
| 兜底宽度只有当前边能改 | 存储按「屏幕 × 边」，UI 只编辑当前边 | V0.1 单屏，够用；多屏时再决定要不要在设置页选边 |
| 开机启动只在 release 可用 | `cfg!(debug_assertions)` 判定 | dev 的 exe 在 `target/debug`，写进注册表会留下一个失效启动项 |
| 置顶挡不住独占全屏与 UAC | 重申只解决"被另一个 TOPMOST 抢到上面" | 无边框全屏的游戏/播放器**会被柱体盖住**，这是"始终可见"的代价 |
| 面板不随缩放缩小 | `k_panel = max(uiScale, 1) × dpr` | 设计如此：面板是文字，0.6 时字号只剩 7.2 CSS px |
| hover 提亮 | `.column:hover { filter: brightness(1.2) }` | 柱窗口不被激活时 Chromium 的 hover 更新不可靠，需真实鼠标确认；无效就改"常亮 + 点击闪一下" |
| `settings_get` / `settings_set` 未实现 | 通用键值命令还是空 | 现有设置都走专用命令（`ui_*` / `app_*` / `timer_*`），等 SQLite 落地再统一 |
| 没有 Session 记录 | `currentSessionId` 恒为 null，不进 `focus_sessions` | 统计（M6）与"每轮都留痕"都要它；SQLite 三表落地时补 |
| `timer:completed` 事件暂不发 | 阶段切换只发 state-changed + phase-changed | 它属于统计口径（M6），那时与 `focus_sessions` 一起接 |
| 运行页由宿主内渲染 | `runPage.kind` 为 `timer` / `todo` / `clock` / `calc`；番茄钟模板在 `PanelView.vue`，另三页在 `components/panel/` | 宿主只认 `kind` 不认 id；加页面 = 加一个 `kind` 分支 + 一个组件 |
| 待办与计时还在 `settings.json` | `todo.board` / `clock.board` 两个键，整份 JSON 覆盖写 | M2 建库时搬进 `todos` / `clocks` 表，键名不变（ADR-007 §3）；现在建表等于替还没定的统计口径先定形状 |
| 设置页的配置由宿主代读代写 | `ModuleSettingsPage.config` 是宿主内的两个函数（`getTimerConfig` / `updateTimerConfig`） | 只有内置模块，直接调 `timer_*` 命令；`items` 声明与这两个函数分开，以后换实现不动声明 |
| 吃掉屏幕边缘 2 vpx | 主动接受，可关 | 兜底宽度可设到 0（那条柱直接不画）；位置选择交给用户 |

## 四、未决

1. 并列上限 4 条是否合适？取决于真实模块数。
2. `length` 默认 90 vpx 是否偏短？需要真实用一轮。
3. `ui.scale` 与 `length` 两个旋钮都能改变视觉大小，用户可能觉得重复。是否把 `length` 收进"柱体"设置、`ui.scale` 收进"外观"设置？
4. 要不要加**单实例保护**？曾出现两个 `prismbar.exe` 同时跑（Vite 端口冲突后留下的进程），两个实例会抢同一个 `settings.json` 与同一条边。
5. 横向贴边（上/下边）时，点中位置容易落在最外那条柱上。合并成应用设置后"点开设置"不再算意外，但"想点番茄钟却开了设置"仍是真风险，等真实用一轮看要不要把它从命中里排掉。
6. 置顶重申要不要给"全屏时让位"的反向偏好？它需要全屏检测（SetWinEventHook 不够，要判前台窗口是否覆盖整块屏），属 M4 的范围。

## 五、文档欠账

1. `docs/彩虹柱 V0.1 技术方案与开源拆解.md` 是初版基线，部分内容已被 ADR 取代；只做"冲突时以 ADR 为准"的声明，不回头重写全文。
2. 每个 ADR 里的"未决"小节在决定后要并入正文，不留悬空条目。
3. `GLOSSARY-术语表.md` 还有三处落后于代码，与本轮无关，单独清：§2「间隙 `gap`」（柱间已无缝隙）、§4「浮动 / 离边距离 `inset`」（字段已从 `WindowAnchor` 删除）、§5「厚度 = `Σ barWidth + gap × (柱数 − 1)`」（现为 `Σ barWidth`）。
