# TODO.md

> 唯一的待办与进度清单。做完的删掉，不留"已完成"堆积。
> 规则在 `AGENTS.md`，验收标准在 `docs/ADR-008-里程碑与验收标准.md`。

## 一、当前状态

| 项 | 值 |
|---|---|
| 阶段 | M1 已实机跑通并提交（`c217aec`）；**2026-11-22 设计更新后 M1 需返工**：尺寸体系（ADR-011）、三区语义与贴边穿透（ADR-003 §2.2 / §2.8） |
| 环境 | node v24.13.0 · pnpm 10.28.2（均在 `D:\app\node-v24.13.0-win-x64`） · Rust 1.100 stable-msvc · WebView2 157 |
| 未验 | 150% / 175% DPI 下的贴边与拖动（本机 100% 单屏）；三角 `:hover` 需真实鼠标确认 |
| 运行方式 | `pnpm tauri dev`（会自己起 Vite）。**不要**只跑 `pnpm run dev`——那只起前端，没有桌面外壳 |

## 二、可立即推进

1. **M1 返工**（阻塞 M1.5，改的都是壳的地基）
   - 锚点改为存 `width` / `height` / `inset`，`thickness` / `length` 变派生只读量；旧 `settings.json` 按 ADR-011 §5 迁移一次
   - vpx 落地：CSS 侧 `--vpx` 变量，Rust 侧一个换算函数，两处之外不出现尺寸换算
   - 方向由宽高比推导；最小尺寸用两个不变量（垂直于边 ≥ 14、沿边 ≥ 168）；方向翻转时换边并重算 `offsetRatio`
   - 三区改名 `zoneA` / `zoneB` / `zoneC`；A = `onRestart`、B = 开面板、C = `onToggle`；右键三区统一开面板
   - 四态状态机（`docked` / `woken` / `dragging` / `floating`）+ `set_ignore_cursor_events` + Rust 侧 100ms 矩形轮询唤醒
   - 拖动改自由拖动，每帧 clamp 到工作区；**删掉"松手强制吸附"**
   - capabilities 加 `core:window:allow-set-ignore-cursor-events`；顺手删掉已无人调用的 `allow-start-dragging`
2. **M1.5 模块壳**（ADR-002）
   - `plugins/` 扫描与惰性校验、`modules.json` 缓存重建
   - 悬浮面板窗口（`panel`）+ 切换条 + 内容区 + 设置模块（已添加列表 / `⠿` 排序 / 删除可撤销 / 可添加列表）
   - 安装：文件对话框选 zip、`packages/` 一键装回
   - iframe 沙箱 + `postMessage` RPC + `permissions` 白名单 + `bar.onRestart` / `bar.onToggle`
3. **M2 计时核心**（ADR-004 / ADR-007）：`timer_*` 命令 + SQLite + 恢复语义。
4. **装饰层渲染**：`frame` 与 `sub-bar`（ADR-003 §2.3 契约已定，宿主渲染待补）。

## 三、已知偏差与硬限制

| 项 | 现状 | 说明 |
|---|---|---|
| 悬停反馈 | 三角的 `:hover` 提亮在本机自动化里观察不到 | 柱窗口不被激活，Chromium 对 hover 的更新不可靠；需真实鼠标确认，若确实不生效就改成"常亮 + 点击后闪一下" |
| 拖动激活 | 拖动用 `SetWindowPos(SWP_NOACTIVATE)`，已避开激活 | 若以后改用 Tauri 的 `set_position`，会把焦点抢走 |
| 两处 3px 阈值 | 前端判断点击、Rust 判断是否搬窗口 | 同一个口径写了两遍，改阈值时两处一起改 |
| 柱体尺寸写死 | `tauri.conf.json` 与 `BarView` 里仍是 18×350 | ADR-011 落地时改为从锚点读 |
| 三区命名残留 | 代码里仍是 `capTop` / `capBottom` | 按 ADR-003 §2.1 改 `zoneA` / `zoneC` |

## 四、未决

1. C 区内的 ⏸/▶ 图标在 14 vpx 宽内是否可读？实机看过再定（可能只保留形变）。
2. `wakeHoldMs = 400` / `redockDelayMs = 1200` / `wakeMargin = 2 vpx` 三个参数写死还是进设置高级项？
3. `woken` 态内移 2 vpx 要不要过渡动画？（倾向不做——过渡期间命中区在动。）
4. 设置页是否暴露 `padIn` / `padAlong`？（当前定：不暴露，只在高级里显示数值。）
5. 是否需要"柱体尺寸预设"（细 / 标准 / 粗）？先只给连续滑块。
6. 外部模块的模板工程（作者起步用）还没做，M1.5 之后再说。

## 五、文档欠账

1. `docs/OneRing V0.1 技术方案与开源拆解.md` 是初版基线，部分内容已被 ADR 取代；只做"冲突时以 ADR 为准"的声明，不回头重写全文。
2. 每个 ADR 里的"未决"小节在决定后要并入正文，不留悬空条目。
