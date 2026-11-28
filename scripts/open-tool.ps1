# scripts/open-tool.ps1 — 打开一个工具的「去处」并截图（位置 / 尺寸 / 内容一起看）
#
#   .\scripts\open-tool.ps1                   # 取色窗
#   .\scripts\open-tool.ps1 -Name select     # 框选：点「截屏」卡片 → 覆盖层铺满屏
#   .\scripts\open-tool.ps1 -Keep            # 窗口留着，接着手工点
#
# 走的是真实链路：点柱体 → 点「工具箱」标签 → 点卡片，不直接调命令。
# 截屏与录屏不再有自己的窗口（ADR-015 §4），所以 -Name select 截的是覆盖层。
# 产出：tmp\open-tool-panel.tmp.png（面板）、tmp\open-tool-<name>.tmp.png。

param(
    [ValidateSet('color', 'select')][string]$Name = 'color',
    [switch]$Keep
)

. "$PSScriptRoot/ui-lib.ps1"

$proc = Start-App -Kill
try {
    if ($Name -eq 'select') {
        $target = Start-Select -Process $proc
        Write-Output ('overlay {0}x{1} @ {2},{3}' -f $target.w, $target.h, $target.x, $target.y)
        Write-Output '--- windows ---'
        Write-Output (Format-WindowTable -Process $proc)
        $saved = Save-Window -Window $target -Out (Get-TmpShot 'open-tool-overlay')
        Write-Output ('saved {0}' -f $saved)
    }
    else {
        $tool = Open-Tool -Process $proc -Name $Name
        Write-Output ('tool {0}x{1} @ {2},{3}' -f $tool.w, $tool.h, $tool.x, $tool.y)
        Write-Output '--- windows ---'
        Write-Output (Format-WindowTable -Process $proc)

        $panel = Get-AppWindow -Process $proc -Kind panel | Where-Object { $_.vis } | Select-Object -First 1
        if ($null -ne $panel) {
            Save-Window -Window $panel -Out (Get-TmpShot 'open-tool-panel') | Out-Null
        }
        $toolShot = Save-Window -Window $tool -Out (Get-TmpShot ('open-tool-' + $Name))
        Write-Output ('saved {0}' -f $toolShot)
    }
}
finally {
    if (-not $Keep) { Stop-App -Process $proc }
}
