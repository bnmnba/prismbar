/**
 * 把 src/assets/cursor-pick.svg 栅格化成 src/assets/cursor-pick.png（32×32，透明底）。
 *
 * 为什么要栅格化：Chromium（WebView2 内核）不把 SVG 当光标解码，`cursor: url(x.svg)`
 * 静默失败、退到后面的 `crosshair`。矢量图只作素材，跑起来的是这张 PNG。
 *
 * 用法：pnpm make-cursor
 * 依赖：本机装了 Chrome 或 Edge（脚本自己找；也可用 CHROME_PATH 指定）。
 */
import { spawnSync } from 'node:child_process'
import { existsSync, mkdtempSync, readFileSync, rmSync, statSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { dirname, join, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'

const SIZE = 32
const HOTSPOT = '(1 1)'

const root = resolve(dirname(fileURLToPath(import.meta.url)), '..')
const svgPath = join(root, 'src', 'assets', 'cursor-pick.svg')
const pngPath = join(root, 'src', 'assets', 'cursor-pick.png')

const CANDIDATES = [
  process.env.CHROME_PATH,
  'C:/Program Files/Google/Chrome/Application/chrome.exe',
  'C:/Program Files (x86)/Google/Chrome/Application/chrome.exe',
  'C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe',
  'C:/Program Files/Microsoft/Edge/Application/msedge.exe',
].filter((item) => typeof item === 'string')

const browser = CANDIDATES.find((item) => existsSync(item))
if (browser === undefined) {
  console.error('[make-cursor] 找不到 Chrome / Edge，用 CHROME_PATH 指定可执行文件')
  process.exit(1)
}

if (!existsSync(svgPath)) {
  console.error(`[make-cursor] 缺少素材 ${svgPath}`)
  process.exit(1)
}

// 尺寸交给 CSS：SVG 自己的 width/height 是 26，直接截图会截出 26×26
const html = `<!doctype html><html><head><meta charset="utf-8"><style>
html,body{margin:0;padding:0;background:transparent;overflow:hidden}
svg{display:block;width:${SIZE}px;height:${SIZE}px}
</style></head><body>${readFileSync(svgPath, 'utf8')}</body></html>`

const work = mkdtempSync(join(tmpdir(), 'prismbar-cursor-'))
const htmlPath = join(work, 'cursor.html')
const shotPath = join(work, 'cursor.png')
writeFileSync(htmlPath, html, 'utf8')

try {
  const run = spawnSync(
    browser,
    [
      '--headless=new',
      '--disable-gpu',
      '--hide-scrollbars',
      '--force-device-scale-factor=1',
      // 透明底：光标不能带一块白方块
      '--default-background-color=00000000',
      `--window-size=${SIZE},${SIZE}`,
      `--user-data-dir=${join(work, 'profile')}`,
      `--screenshot=${shotPath}`,
      `file:///${htmlPath.replace(/\\/g, '/')}`,
    ],
    { encoding: 'utf8' },
  )

  if (!existsSync(shotPath)) {
    console.error('[make-cursor] 截图失败')
    console.error(run.stderr)
    process.exit(1)
  }

  const png = readFileSync(shotPath)
  const width = png.readUInt32BE(16)
  const height = png.readUInt32BE(20)
  const colorType = png.readUInt8(25)
  if (width !== SIZE || height !== SIZE || colorType !== 6) {
    console.error(`[make-cursor] 结果不对：${width}×${height} colorType=${colorType}（要 ${SIZE}×${SIZE} RGBA）`)
    process.exit(1)
  }

  writeFileSync(pngPath, png)
  console.log(`[make-cursor] ${width}×${height} RGBA → ${pngPath}（${statSync(pngPath).size} 字节）`)
  console.log(`[make-cursor] CSS 热点固定 ${HOTSPOT}：尖端那个像素就是取样点`)
} finally {
  rmSync(work, { recursive: true, force: true })
}
