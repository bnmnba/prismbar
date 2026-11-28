# scripts/capture.ps1 — 抓屏存 PNG，或读某个像素的颜色
#
#   .\scripts\capture.ps1 -Out tmp\now.tmp.png          # 整个虚拟桌面
#   .\scripts\capture.ps1 -X 1432 -Y 433 -W 468 -H 624 -Out tmp\panel.tmp.png   # 一块
#   .\scripts\capture.ps1 -Pixels "100,300;700,1060"    # 只报颜色，不存图
#
# 两个都做也可以：先存图，再把指定点的颜色打出来。
# 不给 -Out 就落在 tmp\capture-<时间戳>.tmp.png。

param(
    [int]$X = [int]::MinValue,
    [int]$Y = 0,
    [int]$W = 0,
    [int]$H = 0,
    [string]$Out = '',
    [string]$Pixels = ''
)

. "$PSScriptRoot/ui-lib.ps1"

if ($Pixels -ne '') {
    foreach ($pt in $Pixels.Split(';')) {
        $xy = $pt.Split(',')
        # 别写成 $x / $y：PowerShell 变量名不分大小写，会把 -X / -Y 覆盖掉
        $px = [int]$xy[0]
        $py = [int]$xy[1]
        Write-Output ('{0},{1} = {2}' -f $px, $py, (Get-ScreenPixel -X $px -Y $py))
    }
}

if ($Out -eq '' -and ($X -ne [int]::MinValue -or $W -gt 0)) {
    $Out = Get-TmpShot ('capture-' + (Get-Date -Format 'HHmmss'))
}

if ($Out -ne '') {
    $saved = Save-Screen -X $X -Y $Y -W $W -H $H -Out $Out
    $img = [System.Drawing.Image]::FromFile($saved)
    Write-Output ('saved {0} ({1}x{2})' -f $saved, $img.Width, $img.Height)
    $img.Dispose()
}
