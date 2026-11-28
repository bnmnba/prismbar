# ---------------------------------------------------------------------------
# scripts/ui-lib.ps1 — 实机探针的共用件
#
# 用途：在不装测试框架的前提下，从外部操作这个 Tauri 应用——找到柱体 / 面板 /
#       工具窗口，点某处坐标，抓一块屏幕，读某个像素的颜色，按一次快捷键。
#
# 加载方式（只能点源，不能直接运行）：
#   . "$PSScriptRoot/ui-lib.ps1"
#
# 坐标基准
#   面板按 360 vpx 宽建窗、工具窗口按 320 vpx 宽（services/panel_service.rs /
#   tool_service.rs），物理像素 = vpx × ui.scale。下面 $UI 里存的全是「占窗口宽
#   或高的比」，由 468×624 面板、416×676 取色窗的实测像素换算而来，所以
#   ui.scale 改了不用动这里。
#   —— 只有布局本身变了（标签栏多一个标签、卡片换行、按钮挪位置）才要重量一遍，
#      改 $UI 一处即可，所有脚本跟着变。标签栏用 scripts\measure-tabs.ps1 量。
#
# 窗口尺寸带（$Bands）
#   按 468×624 面板实测定的，用来把「柱体 / 面板 / 取色窗」分开；
#   「覆盖层」与「贴图」的尺寸都不固定（前者铺满虚拟屏、后者随选区变），
#   所以先看窗口标题（`彩虹柱 · 覆盖层` / `彩虹柱 · 贴图`），标题对不上才回落到尺寸带。
#   换到别的缩放上看不到窗口时，先用 window.ps1 打印真实尺寸，再改这里一处。
# ---------------------------------------------------------------------------

$ErrorActionPreference = 'Stop'

if (-not ('PrismbarProbe' -as [type])) {
    Add-Type -AssemblyName System.Windows.Forms, System.Drawing
    Add-Type @"
using System;
using System.Runtime.InteropServices;
using System.Text;

public class PrismbarProbe {
    public delegate bool EnumProc(IntPtr h, IntPtr l);

    [DllImport("user32.dll")] public static extern bool EnumWindows(EnumProc cb, IntPtr l);
    [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
    [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern int GetClassName(IntPtr h, StringBuilder s, int n);
    [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
    [DllImport("user32.dll")] public static extern void mouse_event(uint f, uint dx, uint dy, uint d, int extra);
    [DllImport("user32.dll")] public static extern void keybd_event(byte vk, byte scan, uint flags, IntPtr extra);
    [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll")] public static extern IntPtr WindowFromPoint(POINT p);
    [DllImport("user32.dll")] public static extern uint GetDpiForSystem();
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern int GetWindowTextW(IntPtr h, StringBuilder s, int n);

    [StructLayout(LayoutKind.Sequential)] public struct RECT { public int Left, Top, Right, Bottom; }
    [StructLayout(LayoutKind.Sequential)] public struct POINT { public int x, y; }
}
"@
}

$RepoRoot = Split-Path $PSScriptRoot -Parent
$AppExe = Join-Path $RepoRoot 'src-tauri/target/release/prismbar.exe'
$ShotDir = Join-Path $env:USERPROFILE 'Pictures\Prismbar'
$TmpDir = Join-Path $RepoRoot 'tmp'

# 见文件头「坐标基准」：值 = 实测像素 / 该窗口的实测宽（高）
$UI = @{
    ToolboxTab = @{ X = 296.0 / 468.0; Y = 56.0 / 624.0 }
    ColorCard = @{ X = 72.0 / 468.0; Y = 224.0 / 624.0 }
    ShotCard = @{ X = 200.0 / 468.0; Y = 224.0 / 624.0 }
    PipetteBtn = @{ X = 48.0 / 416.0; Y = 196.0 / 676.0 }
    # 以下几个只对取色窗口有效（高 676 那一个）
    TitleBar = @{ X = 150.0 / 416.0; Y = 20.0 / 676.0 } # 标题栏空白处，用来把窗口激活
    CloseBtn = @{ X = 392.0 / 416.0; Y = 22.0 / 676.0 } # 标题栏右端的 ×
    Swatch1 = @{ X = 70.0 / 416.0; Y = 283.0 / 676.0 } # 第一个分组的第一个色卡
}

# 见文件头「窗口尺寸带」：遮屏是一整块屏（每块屏一个 mask-N 窗口），靠面板的 800 上界把它挡在外面；
# 工具窗口靠 460 上界挡住遮屏、靠 500 高度分取色 / 截屏。
$Bands = @{
    Bar = 60 # 短边小于这个像素数就是柱体
    PanelMin = 460 # 面板 468×624（长宽都过线）
    PanelMax = 800 # 覆盖层是整块虚拟屏，比这个宽
    ToolMinW = 300
    ToolMaxW = 460
    ToolColorMinH = 500 # 取色窗 676 高（贴图窗口高度随选区变，所以它先被标题认走）
}

# 标题认窗口：贴图与覆盖层尺寸都不固定
$Titles = @{
    Overlay = '彩虹柱 · 覆盖层'
    Pin = '彩虹柱 · 贴图'
}

# ---------------------------------------------------------------------------
# 环境
# ---------------------------------------------------------------------------

# 上层的 https_proxy / https_proxy 大小写同名会让 Start-Process 直接抛
# 「字典中的关键字重复」，启动子进程前把这几条清掉（只影响本进程环境）。
function Clear-ProxyEnv {
    foreach ($k in @([System.Environment]::GetEnvironmentVariables().Keys)) {
        if ($k -cmatch '^https?_proxy$' -or $k -cmatch '^no_proxy$') {
            [System.Environment]::SetEnvironmentVariable($k, $null, 'Process')
        }
    }
}

function Assert-AppExe {
    if (-not (Test-Path $AppExe)) {
        throw "找不到 $AppExe —— 先跑 pnpm tauri build --no-bundle"
    }
}

# ---------------------------------------------------------------------------
# 启动
# ---------------------------------------------------------------------------

# 启动应用。默认先杀掉已在跑的实例，等柱体出来再返回。
# -Keep 不给（默认）：调用者负责 Stop；脚本结束时一律用 Stop-App 收尾。
function Start-App {
    param(
        [string]$Exe = $AppExe,
        [switch]$Kill,
        [int]$BarTimeoutMs = 15000,
        [string]$ErrorLog
    )

    Clear-ProxyEnv
    Assert-AppExe

    if ($Kill) {
        Get-Process prismbar -ErrorAction SilentlyContinue | Stop-Process -Force
        Start-Sleep -Milliseconds 800
    }

    $sp = @{ FilePath = $Exe; PassThru = $true }
    if ($ErrorLog) {
        if (Test-Path $ErrorLog) { Remove-Item $ErrorLog -Force }
        $sp.RedirectStandardError = $ErrorLog
    }
    $proc = Start-Process @sp

    $bar = Wait-AppWindow -Process $proc -Kind bar -TimeoutMs $BarTimeoutMs
    if ($null -eq $bar) {
        throw "柱体窗口 ${BarTimeoutMs}ms 内没出现（进程 $($proc.Id)）"
    }
    # 刚出现的柱体还没摆到最终位置（apply 在 setup 里跑，几何会晚一拍），等一拍重读
    Start-Sleep -Milliseconds 500
    $bar = Wait-AppWindow -Process $proc -Kind bar -TimeoutMs 2000
    return $proc
}

function Stop-App {
    param([System.Diagnostics.Process]$Process = $null)
    if ($null -ne $Process -and -not $Process.HasExited) {
        Stop-Process -Id $Process.Id -Force -ErrorAction SilentlyContinue
    }
    else {
        Get-Process prismbar -ErrorAction SilentlyContinue | Stop-Process -Force
    }
}

# ---------------------------------------------------------------------------
# 窗口
# ---------------------------------------------------------------------------

# 列出该进程所有「Tauri Window」类别的顶层窗口，含可见性与几何。
# Kind 见 $Bands；-All 时把 other 也带上（诊断用）。
function Get-AppWindow {
    param(
        [Parameter(Mandatory = $true)][System.Diagnostics.Process]$Process,
        [ValidateSet('any', 'bar', 'panel', 'tool-color', 'overlay', 'pin', 'all')][string]$Kind = 'any'
    )

    $procId = $Process.Id
    $rows = New-Object System.Collections.Generic.List[object]
    $cb = [PrismbarProbe+EnumProc]{
        param($h, $l)
        $owner = 0
        [PrismbarProbe]::GetWindowThreadProcessId($h, [ref]$owner) | Out-Null
        if ($owner -eq $procId) {
            $r = New-Object PrismbarProbe+RECT
            [PrismbarProbe]::GetWindowRect($h, [ref]$r) | Out-Null
            $cls = New-Object System.Text.StringBuilder 256
            [PrismbarProbe]::GetClassName($h, $cls, 256) | Out-Null
            if ($cls.ToString() -eq 'Tauri Window') {
                $w = $r.Right - $r.Left
                $ht = $r.Bottom - $r.Top
                $title = New-Object System.Text.StringBuilder 256
                [PrismbarProbe]::GetWindowTextW($h, $title, 256) | Out-Null
                $text = $title.ToString()
                $kind = 'other'
                if ($w -le 0 -or $ht -le 0) { $kind = 'other' }
                elseif ($text -eq $Titles.Pin) { $kind = 'pin' }
                elseif ($text -eq $Titles.Overlay) { $kind = 'overlay' }
                elseif ($w -lt $Bands.Bar -or $ht -lt $Bands.Bar) { $kind = 'bar' }
                elseif ($w -ge $Bands.PanelMin -and $w -le $Bands.PanelMax -and $ht -ge $Bands.PanelMin) { $kind = 'panel' }
                elseif ($w -ge $Bands.ToolMinW -and $w -le $Bands.ToolMaxW -and $ht -ge $Bands.ToolColorMinH) { $kind = 'tool-color' }
                $rows.Add([pscustomobject]@{
                        hwnd  = $h
                        kind  = $kind
                        title = $text
                        vis  = [PrismbarProbe]::IsWindowVisible($h)
                        x    = $r.Left
                        y    = $r.Top
                        w    = $w
                        h    = $ht
                    })
            }
        }
        return $true
    }
    [PrismbarProbe]::EnumWindows($cb, [IntPtr]::Zero) | Out-Null

    if ($Kind -eq 'all') { return $rows }
    return @($rows | Where-Object { $_.kind -eq $Kind })
}

# 等某类窗口出现（只认可见的）。超时返回 $null，不抛——调用者要自己决定报错。
function Wait-AppWindow {
    param(
        [Parameter(Mandatory = $true)][System.Diagnostics.Process]$Process,
        [Parameter(Mandatory = $true)][ValidateSet('bar', 'panel', 'tool-color', 'overlay', 'pin')][string]$Kind,
        [int]$TimeoutMs = 8000,
        [int]$PollMs = 300
    )
    $deadline = (Get-Date).AddMilliseconds($TimeoutMs)
    while ((Get-Date) -lt $deadline) {
        $hit = Get-AppWindow -Process $Process -Kind $Kind | Where-Object { $_.vis } | Select-Object -First 1
        if ($null -ne $hit) { return $hit }
        Start-Sleep -Milliseconds $PollMs
    }
    return $null
}

# 点柱体正中开面板。第一下若只把窗口激活（WebView 的常见情况），再补一下。
function Open-Panel {
    param(
        [Parameter(Mandatory = $true)][System.Diagnostics.Process]$Process,
        $Bar = $null,
        [int]$TimeoutMs = 8000
    )

    $open = Get-AppWindow -Process $Process -Kind panel | Where-Object { $_.vis } | Select-Object -First 1
    if ($null -ne $open) { return $open }

    # 每次点之前重读柱体：它的几何是在 setup 里异步摆的，缓存下来多半是旧值
    for ($try = 1; $try -le 3; $try++) {
        $Bar = Get-AppWindow -Process $Process -Kind bar | Where-Object { $_.vis } | Select-Object -First 1
        if ($null -eq $Bar) {
            $Bar = Wait-AppWindow -Process $Process -Kind bar -TimeoutMs $TimeoutMs
        }
        if ($null -eq $Bar) { throw '柱体窗口没出现' }

        Invoke-Click ($Bar.x + [int]($Bar.w / 2)) ($Bar.y + [int]($Bar.h / 2))
        $panel = Wait-AppWindow -Process $Process -Kind panel -TimeoutMs ([Math]::Max(1200, [int]($TimeoutMs / 3)))
        if ($null -ne $panel) { return $panel }
        Start-Sleep -Milliseconds 500
    }

    Write-Output '--- 面板没打开，当前窗口 ---'
    Write-Output (Format-WindowTable -Process $Process)
    throw '面板没打开（柱体点了 3 次）'
}

function Get-PanelPoint {
    param([Parameter(Mandatory = $true)]$Panel, [Parameter(Mandatory = $true)][string]$Name)
    $p = $UI[$Name]
    return @{ x = $Panel.x + [int]($Panel.w * $p.X); y = $Panel.y + [int]($Panel.h * $p.Y) }
}

function Get-ToolPoint {
    param([Parameter(Mandatory = $true)]$Tool, [Parameter(Mandatory = $true)][string]$Name)
    $p = $UI[$Name]
    return @{ x = $Tool.x + [int]($Tool.w * $p.X); y = $Tool.y + [int]($Tool.h * $p.Y) }
}

# 开一个**有自己窗口**的工具：柱体 → 面板 → 工具箱页 → 点卡片。
# 现在只有取色（`color`）；截屏与录屏点卡片是在屏上框选，走 `Start-Select`。
# CardX/Y 可覆盖卡片落点（占面板宽高的比，一般不用）。
function Open-Tool {
    param(
        [Parameter(Mandatory = $true)][System.Diagnostics.Process]$Process,
        [Parameter(Mandatory = $true)][ValidateSet('color')][string]$Name,
        [double]$CardX = -1,
        [double]$CardY = -1,
        [int]$TimeoutMs = 8000
    )

    $panel = Open-Panel -Process $Process
    # 只用 $panel 的几何；这里不要 Write-Output，否则字符串会混进返回值

    # 标签栏点两下：第一下常常只把面板激活
    $tab = Get-PanelPoint -Panel $panel -Name ToolboxTab
    Invoke-Click $tab.x $tab.y
    Start-Sleep -Milliseconds 350
    Invoke-Click $tab.x $tab.y
    Start-Sleep -Milliseconds 700

    if ($CardX -ge 0) {
        Invoke-Click ($panel.x + [int]($panel.w * $CardX)) ($panel.y + [int]($panel.h * $CardY))
    }
    else {
        $card = Get-PanelPoint -Panel $panel -Name (@{ color = 'ColorCard' }[$Name])
        Invoke-Click $card.x $card.y
    }

    $kind = 'tool-' + $Name
    $tool = Wait-AppWindow -Process $Process -Kind $kind -TimeoutMs $TimeoutMs
    if ($null -eq $tool) { throw "工具窗口（$kind）没打开" }
    Start-Sleep -Milliseconds 900 # 等首屏画完
    return $tool
}

# 让截屏进入"框选"：柱体 → 面板 → 工具箱页 → 点「截屏」卡片 → 等覆盖层铺出来。
# 返回覆盖层窗口（整块虚拟屏），调用者自己决定拖哪一块。
function Start-Select {
    param(
        [Parameter(Mandatory = $true)][System.Diagnostics.Process]$Process,
        [int]$TimeoutMs = 8000
    )

    $panel = Open-Panel -Process $Process

    $tab = Get-PanelPoint -Panel $panel -Name ToolboxTab
    Invoke-Click $tab.x $tab.y
    Start-Sleep -Milliseconds 350
    Invoke-Click $tab.x $tab.y
    Start-Sleep -Milliseconds 700

    $card = Get-PanelPoint -Panel $panel -Name ShotCard
    Invoke-Click $card.x $card.y

    $overlay = Wait-AppWindow -Process $Process -Kind overlay -TimeoutMs $TimeoutMs
    if ($null -eq $overlay) { throw '覆盖层没出现（截屏卡片没点上？）' }
    Start-Sleep -Milliseconds 600 # 等页面画完压暗层
    return $overlay
}

# ---------------------------------------------------------------------------
# 输入
# ---------------------------------------------------------------------------

# 系统 DPI 缩放（1.0 = 100%）。贴图窗口里的尺寸全是 CSS px，点它上面的按钮
# 要换成物理像素：物理 = CSS × 这个系数。
function Get-UiScale {
    return [PrismbarProbe]::GetDpiForSystem() / 96.0
}

# 贴图那三个按钮的中心（物理像素）。布局见 views/PinView.vue：
# 窗口 = 图 + 一条 24 CSS px 的标题栏，三个按钮贴右、占满栏高、无内边距无外边距，
# 每个 30 × 24，从左到右是 复制 / 保存 / 关闭，所以离窗口右边分别是 75 / 45 / 15。
# 栏默认在图上方，窗口顶离屏幕顶不足一条栏时落到下方——与 Rust 的判定同一条。
function Get-PinButton {
    param(
        [Parameter(Mandatory = $true)]$Pin,
        [Parameter(Mandatory = $true)][ValidateSet('copy', 'save', 'close')][string]$Name
    )
    $offset = @{ copy = 75; save = 45; close = 15 }[$Name]
    $k = Get-UiScale
    $band = [int](24 * $k)
    $center = [int]($band / 2)
    $y = if ($Pin.y -ge $band) { $Pin.y + $center } else { $Pin.y + $Pin.h - $center }
    return @{ x = $Pin.x + $Pin.w - [int]($offset * $k); y = $y }
}

function Invoke-Click {
    param([Parameter(Mandatory = $true)][int]$X, [Parameter(Mandatory = $true)][int]$Y)
    [PrismbarProbe]::SetCursorPos($X, $Y) | Out-Null
    Start-Sleep -Milliseconds 130
    [PrismbarProbe]::mouse_event(0x0002, 0, 0, 0, 0)
    Start-Sleep -Milliseconds 60
    [PrismbarProbe]::mouse_event(0x0004, 0, 0, 0, 0)
}

# 拖一条直线：按下 → 分几步移动（Rust 每步读一次 GetCursorPos）→ 松开。
# 步数不要太少：一次跳到位时中间的 `pointermove` 可能被合成，选区会只剩一个点。
function Invoke-Drag {
    param(
        [Parameter(Mandatory = $true)][int]$X1, [Parameter(Mandatory = $true)][int]$Y1,
        [Parameter(Mandatory = $true)][int]$X2, [Parameter(Mandatory = $true)][int]$Y2,
        [int]$Steps = 10
    )
    [PrismbarProbe]::SetCursorPos($X1, $Y1) | Out-Null
    Start-Sleep -Milliseconds 140
    [PrismbarProbe]::mouse_event(0x0002, 0, 0, 0, 0)
    Start-Sleep -Milliseconds 90
    for ($i = 1; $i -le $Steps; $i++) {
        $x = [int]($X1 + ($X2 - $X1) * $i / $Steps)
        $y = [int]($Y1 + ($Y2 - $Y1) * $i / $Steps)
        [PrismbarProbe]::SetCursorPos($x, $y) | Out-Null
        Start-Sleep -Milliseconds 45
    }
    Start-Sleep -Milliseconds 90
    [PrismbarProbe]::mouse_event(0x0004, 0, 0, 0, 0)
}

function Invoke-Key {
    param(
        # 虚拟键码，按下的顺序。**不能标 Mandatory**：PowerShell 不接受给必填参数传空数组，
        # 而"只按一个键"（框选之后按 Enter）正是这个函数最常用的一次调用。
        [byte[]]$Modifiers = @(),
        [Parameter(Mandatory = $true)][byte]$Key
    )
    foreach ($m in $Modifiers) { [PrismbarProbe]::keybd_event($m, 0, 0, [IntPtr]::Zero) }
    Start-Sleep -Milliseconds 80
    [PrismbarProbe]::keybd_event($Key, 0, 0, [IntPtr]::Zero)
    Start-Sleep -Milliseconds 80
    [PrismbarProbe]::keybd_event($Key, 0, 2, [IntPtr]::Zero)
    for ($i = $Modifiers.Count - 1; $i -ge 0; $i--) {
        [PrismbarProbe]::keybd_event($Modifiers[$i], 0, 2, [IntPtr]::Zero)
    }
}

# ---------------------------------------------------------------------------
# 抓屏 / 取色
# ---------------------------------------------------------------------------

function Get-ShotCount {
    if (-not (Test-Path $ShotDir)) { return 0 }
    return @(Get-ChildItem $ShotDir -Filter *.png -ErrorAction SilentlyContinue).Count
}

function Get-NewestShot {
    if (-not (Test-Path $ShotDir)) { return $null }
    $f = Get-ChildItem $ShotDir -Filter *.png -ErrorAction SilentlyContinue |
        Sort-Object LastWriteTime -Descending | Select-Object -First 1
    if ($null -eq $f) { return $null }
    return $f.FullName
}

# 存一块屏幕到 PNG。不给 X/Y/W/H 就抓整个虚拟桌面。
function Save-Screen {
    param(
        [int]$X = [int]::MinValue,
        [int]$Y = 0,
        [int]$W = 0,
        [int]$H = 0,
        [Parameter(Mandatory = $true)][string]$Out
    )
    if ($X -eq [int]::MinValue -or $W -le 0 -or $H -le 0) {
        $vs = [System.Windows.Forms.SystemInformation]::VirtualScreen
        $X = $vs.Left; $Y = $vs.Top; $W = $vs.Width; $H = $vs.Height
    }
    $dir = Split-Path $Out -Parent
    if ($dir -and -not (Test-Path $dir)) { New-Item -ItemType Directory -Path $dir -Force | Out-Null }
    $bmp = New-Object System.Drawing.Bitmap $W, $H
    $g = [System.Drawing.Graphics]::FromImage($bmp)
    try {
        $g.CopyFromScreen($X, $Y, 0, 0, $bmp.Size)
        $bmp.Save($Out, [System.Drawing.Imaging.ImageFormat]::Png)
    }
    finally {
        $g.Dispose(); $bmp.Dispose()
    }
    return $Out
}

# 存一个窗口（按它的当前几何）
function Save-Window {
    param([Parameter(Mandatory = $true)]$Window, [Parameter(Mandatory = $true)][string]$Out)
    return Save-Screen -X $Window.x -Y $Window.y -W $Window.w -H $Window.h -Out $Out
}

# 临时截图落点：tmp/<名字>.tmp.png（.gitignore 已忽略 tmp/）
function Get-TmpShot {
    param([Parameter(Mandatory = $true)][string]$Name)
    if (-not (Test-Path $TmpDir)) { New-Item -ItemType Directory -Path $TmpDir -Force | Out-Null }
    return (Join-Path $TmpDir "$Name.tmp.png")
}

function Get-ScreenPixel {
    param([Parameter(Mandatory = $true)][int]$X, [Parameter(Mandatory = $true)][int]$Y)
    $bmp = New-Object System.Drawing.Bitmap 1, 1
    $g = [System.Drawing.Graphics]::FromImage($bmp)
    try {
        $g.CopyFromScreen($X, $Y, 0, 0, $bmp.Size)
        $c = $bmp.GetPixel(0, 0)
    }
    finally {
        $g.Dispose(); $bmp.Dispose()
    }
    return ('#{0:X2}{1:X2}{2:X2}' -f $c.R, $c.G, $c.B)
}

# 剪贴板里的图有多大；没有图返回 $null
function Get-ClipboardImageSize {
    $img = Get-Clipboard -Format Image -ErrorAction SilentlyContinue
    if ($null -eq $img) { return $null }
    $s = '{0}x{1}' -f $img.Width, $img.Height
    $img.Dispose()
    return $s
}

# ---------------------------------------------------------------------------
# 报告
# ---------------------------------------------------------------------------

function Format-WindowTable {
    param([Parameter(Mandatory = $true)]$Process)
    $rows = Get-AppWindow -Process $Process -Kind all
    if ($rows.Count -eq 0) { return '（没有 Tauri 窗口）' }
    return ($rows | ForEach-Object {
            '{0,-10} {1} {2,5}x{3,-5} @{4},{5}' -f $_.kind, $(if ($_.vis) { 'V' } else { '-' }), $_.w, $_.h, $_.x, $_.y
        }) -join "`n"
}

function Write-Result {
    param([string]$Name, $Value)
    Write-Output ('{0,-24} {1}' -f ($Name + ':'), $Value)
}
