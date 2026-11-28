# scripts/verify-color.ps1 — 吸管取色全流程（点按钮 → 藏窗 → 点屏幕 → 剪贴板 → 回前台）
#
#   .\scripts\verify-color.ps1                       # 在默认落点取色
#   .\scripts\verify-color.ps1 -TargetX 200 -TargetY 600
#
# 验的四件事：
#   1. 点「吸管取色」后工具窗口确实藏起来了；
#   2. 取色那一下点击没有漏到下面的窗口（把 -TargetX/Y 指到一个"点一下就会变样"
#      的地方最能看出来，比如侧栏的会话条目——取完那张截图里高亮不该跳走）；
#   3. 剪贴板拿到的 HEX 与事先采样的像素一致；
#   4. 取完工具窗口回到前台。
#
# 产出：tmp\verify-color-before.tmp.png（窗口）、tmp\verify-color-after.tmp.png（整屏）。

param(
    [int]$TargetX = -1,
    [int]$TargetY = -1
)

. "$PSScriptRoot/ui-lib.ps1"

$vs = [System.Windows.Forms.SystemInformation]::VirtualScreen
if ($TargetX -lt 0) { $TargetX = $vs.Left + [int]($vs.Width / 6) }
if ($TargetY -lt 0) { $TargetY = $vs.Top + [int]($vs.Height * 0.75) }

$proc = Start-App -Kill
try {
    $tool = Open-Tool -Process $proc -Name color
    Write-Result 'tool' ('{0}x{1} @ {2},{3}' -f $tool.w, $tool.h, $tool.x, $tool.y)

    Save-Window -Window $tool -Out (Get-TmpShot 'verify-color-before') | Out-Null

    Set-Clipboard -Value 'before-pick'
    Start-Sleep -Milliseconds 200

    $pt = Get-ToolPoint -Tool $tool -Name PipetteBtn
    Invoke-Click $pt.x $pt.y
    Start-Sleep -Milliseconds 900
    $hidden = $null -eq (Get-AppWindow -Process $proc -Kind tool-color | Where-Object { $_.vis })
    Write-Result 'tool_hidden' $hidden

    # 采样前先把光标挪到落点：光标所在处的 hover 高亮会改变那一块的颜色，
    # 不挪就会拿"光标不在时"的颜色去跟"光标在时"取到的值比，必然对不上
    [PrismbarProbe]::SetCursorPos($TargetX, $TargetY) | Out-Null
    Start-Sleep -Milliseconds 250
    $expected = Get-ScreenPixel -X $TargetX -Y $TargetY
    if ($hidden) {
        Invoke-Click $TargetX $TargetY
        Start-Sleep -Milliseconds 1200
    }
    else {
        Write-Output '取色没开始（窗口还可见），跳过取样'
    }

    $clip = Get-Clipboard -Raw
    Write-Result 'target' ('{0},{1} 期望 {2}' -f $TargetX, $TargetY, $expected)
    Write-Result 'clipboard' $clip
    Write-Result 'match' ($clip -eq $expected)

    $back = Get-AppWindow -Process $proc -Kind tool-color | Where-Object { $_.vis } | Select-Object -First 1
    Write-Result 'tool_back' ($null -ne $back)
    if ($null -ne $back) {
        Write-Result 'tool_foreground' ([PrismbarProbe]::GetForegroundWindow() -eq $back.hwnd)
    }

    Save-Screen -Out (Get-TmpShot 'verify-color-after') | Out-Null
    Write-Result 'alive' (-not $proc.HasExited)
}
finally {
    Stop-App -Process $proc
}
