# TODO.md

> 唯一的待办与进度清单。做完的删掉，不留"已完成"堆积。
> 规则在 `AGENTS.md`，验收标准在 `docs/ADR-008-里程碑与验收标准.md`。

## 一、当前状态

| 项 | 值 |
|---|---|
| 阶段 | **M0 完成**（脚手架可跑、柱窗口按锚点定位、`cargo test` 8 项通过） |
| 代码量 | 前端 7 个文件、Rust 6 个文件，全部围绕"柱窗口能正确贴边" |
| 环境 | Node 22 / pnpm 10.34.9 / Rust 1.100.0 / VS2022 + Win SDK / WebView2 157，均已验证 |

## 二、可立即推进

1. **M1 贴边柱**（按 ADR-003 重写，验收见 ADR-008）
   - `BarView` 拆三区：`capTop` / `body` / `capBottom`，三角用 `clip-path: polygon()`
   - 宿主骨架只读 BarSpec，未占柱时渲染固定灰块
   - 下三角命中区向 `padAlong` 延伸（14×11 → 14×35）
   - 沿边拖动 + 松手吸附最近边缘 + 锚点持久化
   - 点击柱体不抢焦点（`focused(false)`，按需补 `WS_EX_NOACTIVATE`）
2. **M1.5 模块壳**（ADR-002）
   - `plugins/` 扫描与惰性校验、`modules.json` 缓存重建
   - 悬浮面板窗口 + 模块切换 + 设置模块（已添加列表、排序、删除、可添加列表）
   - 安装：文件对话框选 zip、`packages/` 一键装回
   - iframe 沙箱 + `postMessage` RPC + `permissions` 白名单
3. **M2 计时核心**（ADR-004 / ADR-007），前提是 M1.5 已把"计时器作为模块"的位子留好

## 三、已知偏差（要修，别忘）

| 偏差 | 现状 | 应该 |
|---|---|---|
| 柱高语义 | `BarRail` / `useBar` 用 `fill = remaining / total` | `fill = elapsed / total`（ADR-003 §2.3），M1 一并改 |
| 柱体交互 | 单区点击（M0 占位） | 三区 + 模块回调（ADR-003 §2.2） |
| 命令 | 只有 `app_ping` / `window_get_anchor` / `window_set_anchor` | 按里程碑补（ADR-006 §2） |
| 注释引用 | `src/composables/useBar.ts` 注释写「AGENTS.md §5」 | 改指 `ADR-004 §7`（M1 重写时一并改，本轮不动代码） |

## 四、未决（要实机或产品判断才能定）

1. 上三角是否要有独立语义（如"跳过当前阶段"）？现在并入 `onPrimary`。（ADR-003 §4）
2. 14px 宽的下三角内放 ⏸/▶ 图标是否可读？M1 实机看一眼再定。
3. 外部模块的模板工程（作者起步用）还没做，M1.5 之后再说。

## 五、文档欠账

1. `docs/OneRing V0.1 技术方案与开源拆解.md` 是初版基线，部分内容已被 ADR 取代；只做"冲突时以 ADR 为准"的声明，不回头重写全文。
2. 每个 ADR 里的"未决"小节在决定后要并入正文，不留悬空条目。
