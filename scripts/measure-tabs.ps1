# scripts/measure-tabs.ps1 — 量面板标签栏里每个标签的位置（重测 $UI.ToolboxTab 用）
#
#   .\scripts\capture.ps1 -Out tmp\panel.tmp.png       # 先把面板截下来
#   .\scripts\measure-tabs.ps1 -Png tmp\panel.tmp.png
#
# 扫描一条横带里的亮像素，把连成片的一段当成一个标签，打印每段的起止与中心 x。
# 中文标签每个字是一个 14~15px 的独立块，所以要按"字"读、按相邻间隔把它们拼回标签：
# 间隔小于 20px 的字属于同一个标签。最后一行给出可直接填进 $UI 的比例。
#
# -Y1/-Y2 是标签文字所在的横带（按 468×624 面板实测，56 是文字中线）。

param(
    [Parameter(Mandatory = $true)][string]$Png,
    [int]$Y1 = 44,
    [int]$Y2 = 68,
    [int]$Brightness = 260, # R+G+B 超过它算文字像素（暗色主题下就够了）
    [int]$MinGlyph = 8,    # 小于这个宽度当噪点丢掉
    [int]$GlyphGap = 20,   # 相邻字的间距小于它，算同一个标签
    [double]$PanelW = 468  # 截图里面板的实际宽度，用来把中心换算成比例
)

Add-Type -AssemblyName System.Drawing

$bmp = [System.Drawing.Bitmap]::FromFile($Png)
try {
    $cols = New-Object bool[] $bmp.Width
    for ($x = 0; $x -lt $bmp.Width; $x++) {
        for ($y = $Y1; $y -le $Y2; $y++) {
            $c = $bmp.GetPixel($x, $y)
            if (($c.R + $c.G + $c.B) -gt $Brightness) { $cols[$x] = $true; break }
        }
    }
}
finally { $bmp.Dispose() }

# 第一遍：连续亮列成段（段 = 一个字，偶尔两个连成一片）
$glyphs = New-Object System.Collections.Generic.List[object]
$start = -1
for ($x = 0; $x -lt $cols.Count; $x++) {
    if ($cols[$x] -and $start -lt 0) { $start = $x }
    elseif (-not $cols[$x] -and $start -ge 0) {
        if (($x - $start) -ge $MinGlyph) { $glyphs.Add(@($start, ($x - 1))) }
        $start = -1
    }
}
if ($start -ge 0) { $glyphs.Add(@($start, ($cols.Count - 1))) }
if ($glyphs.Count -eq 0) { Write-Output '没扫到文字（先确认 -Y1/-Y2 落在标签栏上）'; exit 1 }

# 第二遍：挨得近的段并成一个标签
$labels = New-Object System.Collections.Generic.List[object]
$cur = @($glyphs[0][0], $glyphs[0][1])
for ($i = 1; $i -lt $glyphs.Count; $i++) {
    if (($glyphs[$i][0] - $cur[1]) -lt $GlyphGap) { $cur[1] = $glyphs[$i][1] }
    else {
        $labels.Add($cur)
        $cur = @($glyphs[$i][0], $glyphs[$i][1])
    }
}
$labels.Add($cur)

$i = 0
foreach ($l in $labels) {
    $i++
    $center = [int](($l[0] + $l[1]) / 2)
    Write-Output ('标签 {0}: x {1}..{2}  中心 {3}  比例 {4:F4}' -f $i, $l[0], $l[1], $center, ($center / $PanelW))
}
Write-Output ''
Write-Output ('一共 {0} 个标签；把要点的那个的「中心」填进 ui-lib.ps1 的 $UI.ToolboxTab（写成 中心/468）' -f $labels.Count)
