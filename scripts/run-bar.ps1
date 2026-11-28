# scripts/run-bar.ps1 — 带 stderr 启动一次，追踪柱体几何，再看有没有报错
#
#   .\scripts\run-bar.ps1                  # 跑 12 秒后杀掉
#   .\scripts\run-bar.ps1 -Seconds 30 -Keep # 跑 30 秒，进程留着（后面接别的脚本）
#
# 只做三件事：杀掉旧进程、带 -RedirectStandardError 启动、每 0.5 秒打一行窗口几何。
# 柱体「起来但看不见」「位置不对」「启动就退」都先用它看。

param(
    [int]$Seconds = 12,
    [switch]$Keep
)

. "$PSScriptRoot/ui-lib.ps1"

$errLog = Join-Path $TmpDir 'run-bar.tmp.err.log'
if (-not (Test-Path $TmpDir)) { New-Item -ItemType Directory -Path $TmpDir -Force | Out-Null }
$proc = Start-App -Kill -ErrorLog $errLog
$vs = [System.Windows.Forms.SystemInformation]::VirtualScreen
Write-Output ('started pid={0} screen={1}x{2}' -f $proc.Id, $vs.Width, $vs.Height)

$sw = [Diagnostics.Stopwatch]::StartNew()
for ($i = 0; $i -lt ($Seconds * 2); $i++) {
    Start-Sleep -Milliseconds 500
    if ($proc.HasExited) {
        Write-Output ('EXIT t={0}ms code={1}' -f $sw.ElapsedMilliseconds, $proc.ExitCode)
        break
    }
    $rows = (Get-AppWindow -Process $proc -Kind all | ForEach-Object {
            '{0}{1} {2}x{3}@{4},{5}' -f $_.kind, $(if ($_.vis) { 'V' } else { 'h' }), $_.w, $_.h, $_.x, $_.y
        }) -join ' | '
    Write-Output ('t={0,5}ms [ {1} ]' -f $sw.ElapsedMilliseconds, $rows)
}

if (Test-Path $errLog) {
    $err = Get-Content $errLog -Encoding UTF8 -Raw
    if ($null -ne $err -and $err.Trim() -ne '') {
        Write-Output '--- stderr ---'
        Write-Output $err.Trim()
    }
}

if (-not $Keep) { Stop-App -Process $proc }
