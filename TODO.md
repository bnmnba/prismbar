# TODO.md

> 唯一的待办与进度清单。做完的删掉，不留"已完成"堆积。
> 规则在 `AGENTS.md`，名词在 `docs/GLOSSARY-术语表.md`，验收标准在 `docs/ADR-008-里程碑与验收标准.md`。

## 一、当前状态

| 项 | 值 |
|---|---|
| 阶段 | **M1 已按最终形态返工完成**（细条 + 多柱并列 + 单交互区 + vpx），实机逐像素验证；下一步 M1.5 模块壳 |
| 环境 | node v24.13.0 · pnpm 10.28.2（均在 `D:\app\node-v24.13.0-win-x64`） · Rust 1.100 stable-msvc · WebView2 157 |
| 未验 | 150% / 175% DPI 下的贴边与拖动（本机 100% 单屏）；真实鼠标下的 hover 提亮与右键响应 |
| 运行方式 | `pnpm tauri dev`（会自己起 Vite）。**不要**只跑 `pnpm run dev`——那只起前端，没有桌面外壳 |

## 二、可立即推进

1. **M1.5 模块壳**（ADR-002）
   - `plugins/` 扫描与惰性校验、`modules.json` 缓存重建
   - 悬浮面板窗口（`panel`）+ 切换条 + 内容区 + 设置模块（已添加列表 / `⠿` 排序 / 删除可撤销 / 可添加列表）
   - 安装：文件对话框选 zip、`packages/` 一键装回
   - iframe 沙箱 + `postMessage` RPC + `permissions` 白名单 + `bar.onToggle`
   - 模块清单接上后，替换 `BarView` 里那两条样本柱
2. **M2 计时核心**（ADR-004 / ADR-007）：`timer_*` 命令 + SQLite + 恢复语义；`bar_set_spec` 通路。
3. **装饰层 `frame`**：`edge-strip` 已随细条做完，`frame` 等真有模块需要时再实现。

## 三、已知偏差与硬限制

| 项 | 现状 | 说明 |
|---|---|---|
| 拖动激活 | 拖动与几何变更都用 `SetWindowPos(SWP_NOACTIVATE)` | 换回 Tauri 的 `set_position` 会把焦点抢走 |
| 两处 3px 阈值 | 前端判点击、Rust 判是否搬窗口 | 同一口径写了两遍，改阈值时两处一起改 |
| M1 样本柱 | `BarView` 里两条 demo 柱（`timer` / `demo`） | 仓库里唯一的假数据，M1.5 由模块清单替代 |
| hover 提亮 | `.column:hover { filter: brightness(1.2) }` | 柱窗口不被激活时 Chromium 的 hover 更新不可靠，需真实鼠标确认；无效就改"常亮 + 点击闪一下" |
| `ui.scale` 只有读路径 | 只能手改 `settings.json` | 设置页（M1.5）建好再加 `ui_set_scale`，现在加就是空壳 |
| 吃掉屏幕边缘 7 vpx（两柱） | 主动接受 | 位置选择交给用户；设置页给一句说明 |

## 四、未决

1. 并列上限 4 条是否合适？取决于真实模块数。
2. 柱间间隙 2 vpx 是否够区分相邻两条柱？（实机看两柱之间有明显缝，暂时没问题）
3. `length` 默认 90 vpx 是否偏短？需要真实用一轮。
4. `ui.scale` 与 `length` 两个旋钮都能改变视觉大小，用户可能觉得重复。是否把 `length` 收进"柱体"设置、`ui.scale` 收进"外观"设置？
5. 要不要加**单实例保护**？本轮开发中曾出现两个 `prismbar.exe` 同时跑（一个 Vite 端口冲突导致失败启动但仍留了进程），两个实例会抢同一个 `settings.json` 与同一条边。用 `tauri-plugin-single-instance` 或一个互斥量都行。
6. 外部模块的模板工程（作者起步用）还没做，M1.5 之后再说。

## 五、文档欠账

1. `docs/彩虹柱 V0.1 技术方案与开源拆解.md` 是初版基线，部分内容已被 ADR 取代；只做"冲突时以 ADR 为准"的声明，不回头重写全文。
2. 每个 ADR 里的"未决"小节在决定后要并入正文，不留悬空条目。
