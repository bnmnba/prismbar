# scripts/verify-shot.ps1 — 截屏的两条路：框选贴图、Ctrl+Alt+S 整屏
#
#   .\scripts/verify-shot.ps1          # 框选一块 → 贴图出现 → 保存 / 复制 / 关闭
#   .\scripts\verify-shot.ps1 -Hotkey  # 什么都不开，直接按 Ctrl+Alt+S
#
# 框选这条验五件事：覆盖层铺出来了；拖出 400×300 之后按 Enter，屏上多了一个
# **贴图**窗口，尺寸与位置就是刚才拖的那块；「保存」让 Pictures\Prismbar 多一张
# PNG；「复制」让剪贴板里有一张同尺寸的图；「关闭」之后窗口没了。
# 整屏这条验三件事：剪贴板是整屏尺寸、PNG 多一张、面板没被打开。
#
# 截图里有没有自己的残影仍然靠肉眼：脚本只打印 PNG 路径。
# 贴图按钮的落点按系统 DPI 换算（ui-lib 的 Get-UiScale），混合 DPI 下可能偏。

param(
    [switch]$Hotkey
)

. "$PSScriptRoot/ui-lib.ps1"

$proc = Start-App -Kill
try {
    $before = Get-ShotCount
    Write-Result 'png_before' $before

    if ($Hotkey) {
        Set-Clipboard -Value 'before-hotkey'
        Start-Sleep -Milliseconds 1200
        # Ctrl + Alt + S
        Invoke-Key -Modifiers @(0x11, 0x12) -Key 0x53
        $closed = -not [bool](Get-AppWindow -Process $proc -Kind panel | Where-Object { $_.vis })
        Write-Result 'panel_still_closed' $closed

        # 等 PNG 落地（截屏要藏窗、抓屏、写盘，给足 8 秒）
        for ($i = 0; $i -lt 16; $i++) {
            Start-Sleep -Milliseconds 500
            if ((Get-ShotCount) -gt $before) { break }
        }
        Start-Sleep -Milliseconds 400

        Write-Result 'clipboard_image' (Get-ClipboardImageSize)
        Write-Result 'png_after' (Get-ShotCount)
        Write-Result 'newest_png' (Get-NewestShot)
    }
    else {
        $overlay = Start-Select -Process $proc
        Write-Result 'overlay' ('{0}x{1} @ {2},{3}' -f $overlay.w, $overlay.h, $overlay.x, $overlay.y)

        # 在屏幕中间拖一块 400×300：避开贴边的柱体，也不至于把面板圈进去
        $x1 = [int]($overlay.x + $overlay.w / 2) - 200
        $y1 = [int]($overlay.y + $overlay.h / 2) - 150
        $x2 = $x1 + 400
        $y2 = $y1 + 300
        Invoke-Drag $x1 $y1 $x2 $y2
        Start-Sleep -Milliseconds 300

        # Enter 确认；之后要收起覆盖层、建 WebView2 窗口，给足 12 秒
        Invoke-Key -Key 0x0D
        $pin = Wait-AppWindow -Process $proc -Kind pin -TimeoutMs 12000
        if ($null -eq $pin) { throw '贴图窗口没出现（确认没生效？）' }
        Start-Sleep -Milliseconds 900 # 等图片画上去

        Write-Result 'pin' ('{0}x{1} @ {2},{3}' -f $pin.w, $pin.h, $pin.x, $pin.y)
        # 窗口比图高一条标题栏：高度多 band，图的上沿因此下移 band（栏在上方时）
        $band = [int](24 * (Get-UiScale))
        Write-Result 'pin_size_ok' ($pin.w -eq ($x2 - $x1) -and ($pin.h - $band) -eq ($y2 - $y1))
        Write-Result 'pin_place_ok' (
            [Math]::Abs($pin.x - $x1) -le 2 -and [Math]::Abs(($pin.y + $band) - $y1) -le 2
        )

        # 先把指针落到图上（按钮常驻，不靠悬停；这一步只是让窗口拿到前台）
        Invoke-Click ([int]($pin.x + $pin.w / 2)) ([int]($pin.y + $pin.h / 2))

        $save = Get-PinButton -Pin $pin -Name save
        Invoke-Click $save.x $save.y
        Start-Sleep -Milliseconds 900
        Write-Result 'png_after_save' (Get-ShotCount)

        $copy = Get-PinButton -Pin $pin -Name copy
        Invoke-Click $copy.x $copy.y
        Start-Sleep -Milliseconds 600
        Write-Result 'clipboard_image' (Get-ClipboardImageSize)

        Save-Window -Window $pin -Out (Get-TmpShot 'verify-pin') | Out-Null

        $close = Get-PinButton -Pin $pin -Name close
        Invoke-Click $close.x $close.y
        Start-Sleep -Milliseconds 800
        $gone = $null -eq (Get-AppWindow -Process $proc -Kind pin | Where-Object { $_.vis })
        Write-Result 'pin_closed' $gone
    }

    Write-Result 'alive' (-not $proc.HasExited)
}
finally {
    Stop-App -Process $proc
}
