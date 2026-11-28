# scripts — 实机探针

不装测试框架的那一类验证：从外部操作这个应用，看窗口在不在、位置对不对、点下去有没有反应。
Rust 单测管不到的东西（窗口层级、焦点、剪贴板、真实像素）都靠这一组。

先说三条规矩：

- **只用于 Windows 实机**，全部是 PowerShell 5.1，不需要额外模块。
- **会杀掉正在跑的 `prismbar.exe`**（`Start-App -Kill`）。跑之前先想一下有没有别的事在用。
- **坐标不许写死在脚本里**，一律走 `ui-lib.ps1` 的 `$UI`。布局变了改那一处，别改调用方。

## 公共件

| 文件 | 内容 |
|---|---|
| `ui-lib.ps1` | 窗口枚举与分类（`$Bands`）、点坐标、按键、抓屏、读像素、开面板 / 开工具窗口（`$UI`）。只能点源，不直接运行 |
| `make-cursor.mjs` | **不是探针**：把 `src/assets/cursor-pick.svg` 栅格化成 `src/assets/cursor-pick.png`（32×32 透明）。改完吸管图形跑 `pnpm make-cursor`，找不到浏览器时用 `CHROME_PATH` 指定 |

## 常用

```powershell
.\scripts\window.ps1                      # 现在有哪些窗口、多大、在哪
.\scripts\window.ps1 -Watch 8             # 连着看 8 秒（点下去之后窗口怎么变）
.\scripts\capture.ps1 -Out tmp\now.tmp.png                          # 整屏
.\scripts\capture.ps1 -X 1432 -Y 433 -W 468 -H 624 -Out tmp\p.tmp.png  # 一块
.\scripts\capture.ps1 -Pixels "100,300;700,1060"                    # 只报颜色
.\scripts\run-bar.ps1 -Seconds 20         # 带 stderr 启动，追踪柱体几何
.\scripts\measure-tabs.ps1 -Png tmp\panel.tmp.png   # 量标签栏，重定 $UI.ToolboxTab
```

## 布局变了怎么办

`$UI` 里那几个坐标是「实测像素 ÷ 窗口宽」，布局一动就失效。重量的办法：

```powershell
.\scripts\open-tool.ps1 -Keep            # 开一个工具窗口，先别退出
.\scripts\capture.ps1 -Out tmp\panel.tmp.png   # 截下面板
.\scripts\measure-tabs.ps1 -Png tmp\panel.tmp.png
```

最后打印的就是每个标签的中心和比例，把「工具箱」那行的比例填回 `ui-lib.ps1` 的 `$UI.ToolboxTab`。
卡片和按钮没有自动测量，用 `capture.ps1 -X -Y -W -H` 裁出来量像素。

## 走真实链路

```powershell
.\scripts\open-tool.ps1                    # 柱体 → 工具箱 → 取色卡片，截图
.\scripts\open-tool.ps1 -Name select -Keep # 同上，点「截屏」卡片、覆盖层铺满屏，不退出
```

## 四个验收脚本

| 脚本 | 验什么 |
|---|---|
| `verify-color.ps1` | 吸管：点按钮后窗口藏起 → 点屏幕 → 剪贴板 HEX 与采样像素一致 → 窗口回前台。点漏没漏，把 `-TargetX/Y` 指到"点一下就会变样"的地方（如侧栏会话条目），取完截图里高亮不该跳走 |
| `verify-shot.ps1` | 框选贴图：覆盖层出现 → 拖 400×300 → Enter → 贴图窗口的**尺寸与位置**对得上 → 保存多一张 PNG、复制让剪贴板有同尺寸图、关闭后窗口消失 |
| `verify-shot.ps1 -Hotkey` | `Ctrl+Alt+S`：面板全程不打开也能出图出文件 |
| `verify-reopen.ps1` | `×` 只隐藏不销毁；再点卡片 hwnd 不变、上次选的颜色还在 |

```powershell
.\scripts\verify-color.ps1 -TargetX 200 -TargetY 600
.\scripts\verify-shot.ps1
.\scripts\verify-shot.ps1 -Hotkey
.\scripts\verify-reopen.ps1
```

截图一律落在 `tmp\<名字>.tmp.png`（`tmp/` 已被 `.gitignore` 忽略）；截屏产物落在
`%USERPROFILE%\Pictures\Prismbar`。

## 跑不动时先看这几条

1. **报「面板没打开」**：柱体点不到。多半是柱体正好压在任务栏底下（锚点夹取用的是整块显示器、
   不是工作区），脚本会顺带打印当时的窗口表。把柱体挪开再跑，不是脚本的问题。
2. **给 GUI 进程装 `WH_MOUSE_LL` 探针会让取色按钮那一下点击失效**——"用钩子数点击"这条路走不通，
   改「取色前后各截一张，比对某块区域有没有变」。
3. **`Start-Process` 遇到大小写重复的代理变量会直接抛错**（`HTTPS_PROXY` + `https_proxy`）。
   `ui-lib.ps1` 的 `Clear-ProxyEnv` 已经在启动前清掉了，自己起进程时记得也调一次。
4. **整屏截屏涵盖所有屏**：`capture_virtual_screen` 走 `SM_*VIRTUALSCREEN` 那一组，从虚拟原点抓。
   `verify-shot.ps1 -Hotkey` 打出来的 `clipboard_image` 就是这条的口径；只看主屏尺寸用 `capture.ps1` 对照。
5. **贴图上那三个按钮按不到**：落点按系统 DPI 换算（`Get-UiScale`），贴图落在缩放不同的那块屏上会偏几个像素。
   先看 `tmp\verify-pin.tmp.png` 里按钮画在哪。
