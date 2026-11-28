# scripts/verify-reopen.ps1 — 工具窗口的 × 只隐藏不销毁；再点卡片还是同一页、同一个已选颜色
#
#   .\scripts\verify-reopen.ps1
#
# 验四点：点 × 后窗口不可见但对象还在（IsWindowVisible=false 仍能枚举到）、
# 重开后 hwnd 不变、上次选的颜色还在、剪贴板没被重置。
#
# 产出：tmp\verify-reopen-window.tmp.png（重开后的取色窗口）

. "$PSScriptRoot/ui-lib.ps1"

$proc = Start-App -Kill
try {
    $tool = Open-Tool -Process $proc -Name color
    Write-Result 'tool' ('{0}x{1} @ {2},{3}' -f $tool.w, $tool.h, $tool.x, $tool.y)

    # 先点一下标题栏把窗口激活——WebView 的第一下点击常常只用于激活
    $bar = Get-ToolPoint -Tool $tool -Name TitleBar
    Invoke-Click $bar.x $bar.y
    Start-Sleep -Milliseconds 400

    $sw = Get-ToolPoint -Tool $tool -Name Swatch1
    Invoke-Click $sw.x $sw.y
    Start-Sleep -Milliseconds 700
    $clipAfterSwatch = Get-Clipboard -Raw
    Write-Result 'clip_after_swatch' $clipAfterSwatch

    # 点 ×：只隐藏
    $close = Get-ToolPoint -Tool $tool -Name CloseBtn
    Invoke-Click $close.x $close.y
    Start-Sleep -Milliseconds 800
    $visible = [bool](Get-AppWindow -Process $proc -Kind tool-color | Where-Object { $_.vis })
    $exists = [bool](Get-AppWindow -Process $proc -Kind tool-color)
    Write-Result 'visible_after_close' $visible
    Write-Result 'window_still_exists' $exists

    # 再点一次卡片：应当还是同一个窗口
    $again = Open-Tool -Process $proc -Name color
    Write-Result 'reopened' ($null -ne $again)
    Write-Result 'same_hwnd' ($again.hwnd -eq $tool.hwnd)
    Write-Result 'clip_kept' ((Get-Clipboard -Raw) -eq $clipAfterSwatch)
    Write-Result 'saved' (Save-Window -Window $again -Out (Get-TmpShot 'verify-reopen-window'))
    Write-Result 'alive' (-not $proc.HasExited)
}
finally {
    Stop-App -Process $proc
}
