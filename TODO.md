# TODO.md

> 唯一的待办与进度清单。做完的删掉，不留"已完成"堆积。
> 规则在 `AGENTS.md`，名词在 `docs/GLOSSARY-术语表.md`，验收标准在 `docs/ADR-008-里程碑与验收标准.md`。

## 一、当前状态

| 项 | 值 |
|---|---|
| 阶段 | M1 已实机跑通并提交（`c217aec`，当时的形态是 18×350 柱体 + 三区）；**设计已收敛到"极窄细条 + 多柱并列 + 单交互区"，M1 需按新形态返工** |
| 环境 | node v24.13.0 · pnpm 10.28.2（均在 `D:\app\node-v24.13.0-win-x64`） · Rust 1.100 stable-msvc · WebView2 157 |
| 未验 | 150% / 175% DPI 下的贴边与拖动（本机 100% 单屏）；2 vpx 起始刻度在 100% DPI 下是否可见 |
| 运行方式 | `pnpm tauri dev`（会自己起 Vite）。**不要**只跑 `pnpm run dev`——那只起前端，没有桌面外壳 |

## 二、可立即推进

1. **M1 返工**（阻塞 M1.5，改的都是壳的地基）
   - 锚点改为 `{ edge, offsetRatio, inset, monitorId, length }`；`thickness` 由 `Σ barWidth + gap` 派生；旧 `settings.json` 直接重建（ADR-011 §3）
   - vpx 落地：CSS 侧 `--vpx` 变量，Rust 侧一个换算函数，两处之外不出现尺寸换算（ADR-011 §2.2）
   - 形态改细条：3 vpx × 90 vpx，起点/终点刻度各 2 vpx，**删除三区、端头三角、`capH`**
   - 交互砍到一个区：左键开面板并切到该模块、右键 `onToggle`；删除 `onRestart` / `onPrimary` / `onSecondary`
   - **删除穿透与唤醒**：去掉 `set_ignore_cursor_events`、四态状态机、`woken`；同时删掉 `capabilities` 里可能残留的 `allow-set-ignore-cursor-events` 与 `allow-start-dragging`
   - 多柱并列：`BarSpec` 从"全局一份"改为"每模块一份"，宿主按模块顺序排列，上限 4 条
   - 拖动：自由拖动 + 每帧 clamp 工作区；松手时距最近边 < 1 vpx 才吸附
2. **M1.5 模块壳**（ADR-002）
   - `plugins/` 扫描与惰性校验、`modules.json` 缓存重建
   - 悬浮面板窗口（`panel`）+ 切换条 + 内容区 + 设置模块（已添加列表 / `⠿` 排序 / 删除可撤销 / 可添加列表）
   - 安装：文件对话框选 zip、`packages/` 一键装回
   - iframe 沙箱 + `postMessage` RPC + `permissions` 白名单 + `bar.onToggle`
3. **M2 计时核心**（ADR-004 / ADR-007）：`timer_*` 命令 + SQLite + 恢复语义。
4. **装饰层渲染**：`frame`（`edge-strip` 随细条一起做；`sub-bar` 已取消）。

## 三、已知偏差与硬限制

| 项 | 现状 | 说明 |
|---|---|---|
| 拖动激活 | 拖动用 `SetWindowPos(SWP_NOACTIVATE)`，已避开激活 | 若以后改用 Tauri 的 `set_position`，会把焦点抢走 |
| 两处 3px 阈值 | 前端判断点击、Rust 判断是否搬窗口 | 同一个口径写了两遍，改阈值时两处一起改 |
| 柱体尺寸写死 | `tauri.conf.json` 与 `BarView` 里仍是 18×350 | M1 返工时改为按锚点 + 柱数计算 |
| 代码里的旧术语 | 仍是 `owner` / `onPrimary` / `onSecondary` | 按术语表 §8 全部替换 |
| 吃掉屏幕边缘 3 vpx | 主动接受 | 位置选择交给用户；设置页给一句说明 |

## 四、未决

1. 并列上限 4 条是否合适？取决于真实模块数。
2. 柱间间隙 2 vpx 是否够区分相邻两条柱？
3. 起点/终点刻度用 2 vpx 还是 1 vpx？需要实机看。
4. 悬停时是否要"提亮这条柱"以表明可点？先确认 hover 在非激活窗口上是否可靠。
5. `ui.scale` 与 `length` 两个旋钮都能改变视觉大小，用户可能觉得重复。是否把 `length` 收进"柱体"设置、`ui.scale` 收进"外观"设置？
6. 外部模块的模板工程（作者起步用）还没做，M1.5 之后再说。

## 五、文档欠账

1. `docs/彩虹柱 V0.1 技术方案与开源拆解.md` 是初版基线，部分内容已被 ADR 取代；只做"冲突时以 ADR 为准"的声明，不回头重写全文。
2. 每个 ADR 里的"未决"小节在决定后要并入正文，不留悬空条目。
