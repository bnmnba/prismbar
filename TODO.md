# TODO.md

> 唯一的待办与进度清单。做完的删掉，不留"已完成"堆积。
> 规则在 `AGENTS.md`，名词在 `docs/GLOSSARY-术语表.md`，验收标准在 `docs/ADR-008-里程碑与验收标准.md`。

## 一、当前状态

| 项 | 值 |
|---|---|
| 阶段 | **M1.5 面板骨架 + 应用设置模块完成**（兜底柱并入应用设置、两个柱宽分开、缩放可写、开机启动、置顶重申）；下一步是装 / 删 / 排序与 iframe |
| 环境 | node v24.13.0 · pnpm 10.28.2（均在 `D:\app\node-v24.13.0-win-x64`） · Rust 1.100 stable-msvc · WebView2 157 |
| 校验 | `pnpm exec vue-tsc --noEmit`、`cargo check`、`cargo test`（28 passed）均通过（2026-11-22 17:40） |
| 未验 | 设置页三项步进的实机手感；开机启动（只有 release 可用）；置顶重申（要另一个 TOPMOST 窗口压上来才触发）；150% + uiScale 1.8 时面板停在屏幕内；改缩放后柱窗口矩形跟着变；`×` 与 Esc 收起（本轮修了拖动抢点击，需实机点一次） |
| 运行方式 | `pnpm tauri dev`（会自己起 Vite）。**不要**只跑 `pnpm run dev`——那只起前端，没有桌面外壳 |
| 直接打开 | `pnpm tauri build --no-bundle` → `src-tauri/target/release/prismbar.exe`（单文件，双击即开）。冷启动到柱窗可见实测 266 / 286 ms；首启 469 ms（Defender 扫新 exe），再往后是文件缓存命中 |

## 一之二、本轮交接（新会话先读这段）

本轮（应用设置模块）已完成并双绿、**尚未提交**：

- **兜底柱改成应用设置的柱**：模块 id `prefs`，`edge-guard` 这个名字不再存在。它 `removable:false` + `bar.renders:true` + `bar.pin:"last"` + `panel.run:false` + `panel.tab:false`，宿主不认识这个 id（ADR-002 §2.12）。
- **两个柱宽分开**：`bar.tickWidth`（2–6，全局）与 `bar.guardWidth`（2–12，按「屏幕 × 边」各存）。默认都是 2，但改一个不动另一个（ADR-003 §2.4.2）。
- **缩放可写**：`ui_set_scale` 写盘后会重设柱窗矩形、重摆面板并广播。面板的 `--vpx` 用 `max(scale, 1)`，不跟着缩小（ADR-011 §2.7）。
- **开机启动**：`app_get_autostart` / `app_set_autostart` 直写 `HKCU\…\Run`，没有引入新依赖。**开发构建下 `available: false`**，设置页的开关禁用并说明。
- **置顶重申**：`window_service::keep_topmost` 起一条线程挂 `EVENT_SYSTEM_FOREGROUND`，只在"真被压住"时把柱窗挪回 TOPMOST 带顶（ADR-003 §2.6）。
- **「我的」行尾 `›`**：只有有设置页的模块才有；没有设置页的行 `disabled`。
- 面板尺寸夹到工作区 90%，缩放拉到 3.0 也不会比屏幕高。
- **修掉「× 点了没反应」**：标题栏的 `@pointerdown` 会在按钮上冒泡触发 `startDragging()`，
  Windows 上它是同步 `SendMessageW(WM_NCLBUTTONDOWN)`，阻塞 WebView2 UI 线程到拖动结束，
  `mouseup` 收不到 → `click` 判不成点击。现在 `dragPanel` 遇到 `button` 直接返回（不是给每个按钮加 `.stop`，
  将来标题栏再添按钮不必靠记性），`×` 另加 `@pointerdown.stop` 兜一层。
  顺手把 `@click="closePanel"` 换成带 `try/catch` 的 `close()`：之前 invoke 失败是 unhandled rejection，日志里什么都看不到。

接手第一件事：`pnpm tauri dev`，点最外那条柱 → 应直接进「应用设置」页；调虚拟像素 1.0 → 1.5，看柱体是否变粗、面板是否变大；「我的」里两行的 `›` 是否都在。四步任何一步不对，先看 `PanelView.vue` 的 `Page` 联合与 `openRun()` 的落点分支。

## 二、可立即推进

1. **M1.5 模块壳剩余部分**（ADR-002）
   - `plugins/` 扫描与惰性校验、`modules.json` 缓存重建
   - 「我的」里的**装 / 删 / 排序**：`⠿` 拖动排序、删除可撤销、`packages/` 可添加列表、文件对话框选 zip
     （现在这三件事在「我的」页里还没有按钮——`MODULES` 是样本数据，做了管理动作也是假动作）
   - iframe 沙箱 + `postMessage` RPC + `permissions` 白名单 + `bar.onToggle`
   - 模块清单接上后替换 `src/modules/host/demoModules.ts` 整块；`removable` / `bar` / `panel` 三组字段按 ADR-002 §2.6 校验
2. **M2 计时核心**（ADR-004 / ADR-007）：`timer_*` 命令 + SQLite + 恢复语义；`bar_set_spec` 通路。
   番茄钟设置页里那四个只读项（专注 / 短休 / 长休 / 护眼提醒）届时变成可改。
3. **装饰层 `frame`**：`edge-strip` 已随细条做完，`frame` 等真有模块需要时再实现。
4. **应用设置还差的两项**（ADR-002 §2.12 暂不列）：打开数据目录（要 `opener` 能力）、恢复默认（只在真有人要求时加，它会一键抹掉调好的兜底宽度）。

## 三、已知偏差与硬限制

| 项 | 现状 | 说明 |
|---|---|---|
| 拖动激活 | 拖动与几何变更都用 `SetWindowPos(SWP_NOACTIVATE)` | 换回 Tauri 的 `set_position` 会把焦点抢走 |
| 两处 3px 阈值 | 前端判点击、Rust 判是否搬窗口 | 同一口径写了两遍，改阈值时两处一起改 |
| 样本模块 | `demoModules.ts` 两个模块（`timer` / `prefs`） | 仓库里唯一的假数据，M1.5 由模块清单替代 |
| 「我的」只有列表，没有管理按钮 | 装 / 删 / 排序等 M1.5 | 行结构与 `›` 已按 ADR-002 §2.11 做好，接上仓库即可填动作 |
| 没有设置页的行整行不可点 | `disabled` | 删除 / 拖动接上后要重新看这一行的命中区，别让它彻底变死行 |
| 兜底宽度只有当前边能改 | 存储按「屏幕 × 边」，UI 只编辑当前边 | V0.1 单屏，够用；多屏时再决定要不要在设置页选边 |
| 开机启动只在 release 可用 | `cfg!(debug_assertions)` 判定 | dev 的 exe 在 `target/debug`，写进注册表会留下一个失效启动项 |
| 置顶挡不住独占全屏与 UAC | 重申只解决"被另一个 TOPMOST 抢到上面" | 无边框全屏的游戏/播放器**会被柱体盖住**，这是"始终可见"的代价 |
| 面板不随缩放缩小 | `k_panel = max(uiScale, 1) × dpr` | 设计如此：面板是文字，0.6 时字号只剩 7.2 CSS px |
| hover 提亮 | `.column:hover { filter: brightness(1.2) }` | 柱窗口不被激活时 Chromium 的 hover 更新不可靠，需真实鼠标确认；无效就改"常亮 + 点击闪一下" |
| `settings_get` / `settings_set` 未实现 | 通用键值命令还是空 | 现有设置都走专用命令（`ui_*` / `app_*`），等 SQLite 落地再统一 |
| 吃掉屏幕边缘 2 vpx | 主动接受 | 位置选择交给用户；兜底柱的设置项里已有一句说明 |

## 四、未决

1. 并列上限 4 条是否合适？取决于真实模块数。
2. `length` 默认 90 vpx 是否偏短？需要真实用一轮。
3. `ui.scale` 与 `length` 两个旋钮都能改变视觉大小，用户可能觉得重复。是否把 `length` 收进"柱体"设置、`ui.scale` 收进"外观"设置？
4. 要不要加**单实例保护**？曾出现两个 `prismbar.exe` 同时跑（Vite 端口冲突后留下的进程），两个实例会抢同一个 `settings.json` 与同一条边。
5. 外部模块的模板工程（作者起步用）还没做，M1.5 之后再说。
6. 面板已开在某模块的**设置页**时，再点那一条柱：收起（现状），还是切回该模块的运行页？两种都能解释成"我要用它"，等真实用一轮再定。
7. 横向贴边（上/下边）时，点中位置容易落在最外那条柱上。合并成应用设置后"点开设置"不再算意外，但"想点番茄钟却开了设置"仍是真风险，等真实用一轮看要不要把它从命中里排掉。
8. 置顶重申要不要给"全屏时让位"的反向偏好？它需要全屏检测（SetWinEventHook 不够，要判前台窗口是否覆盖整块屏），属 M4 的范围。

## 五、文档欠账

1. `docs/彩虹柱 V0.1 技术方案与开源拆解.md` 是初版基线，部分内容已被 ADR 取代；只做"冲突时以 ADR 为准"的声明，不回头重写全文。
2. 每个 ADR 里的"未决"小节在决定后要并入正文，不留悬空条目。
