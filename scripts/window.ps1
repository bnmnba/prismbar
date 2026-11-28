# scripts/window.ps1 — 打印应用当前的窗口清单（谁可见、多大、在哪）
#
#   .\scripts\window.ps1                 # 看一次
#   .\scripts\window.ps1 -Watch 8        # 连续看 8 秒，每 0.5 秒一行（点下去之后窗口怎么变）
#   .\scripts\window.ps1 -Kill -Watch 8  # 先重启再看
#
# 「找不到工具窗口」时先跑这个：看清楚真实尺寸，再回来改 ui-lib.ps1 的 $Bands。

param(
    [int]$Watch = 0,
    [switch]$Kill
)

. "$PSScriptRoot/ui-lib.ps1"

$proc = Get-Process prismbar -ErrorAction SilentlyContinue | Select-Object -First 1
if ($null -eq $proc -or $Kill) {
    $proc = Start-App -Kill:$Kill
}

if ($Watch -le 0) {
    Write-Output (Format-WindowTable -Process $proc)
    exit 0
}

$vs = [System.Windows.Forms.SystemInformation]::VirtualScreen
Write-Output ("screen={0}x{1}  pid={2}" -f $vs.Width, $vs.Height, $proc.Id)
for ($i = 0; $i -lt ($Watch * 2); $i++) {
    Start-Sleep -Milliseconds 500
    $fg = [PrismbarProbe]::GetForegroundWindow()
    $rows = (Get-AppWindow -Process $proc -Kind all | ForEach-Object {
            '{0}{1}' -f $_.kind, $(if ($_.vis) { 'V' } else { 'h' })
        }) -join ' '
    Write-Output ('t={0,5}ms fg={1} [ {2} ]' -f (($i + 1) * 500), $fg, $rows)
}
