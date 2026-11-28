/**
 * 工具箱里的工具（ADR-015）。
 *
 * 这里只写「有哪些工具、叫什么、现在能不能开」：窗口尺寸在 Rust 的 `tool_service`
 * （窗口几何是系统副作用），卡片外观在页面里。
 */
export interface ToolEntry {
  id: string
  name: string
  summary: string
  /** `false` = 卡片可见但不可点，summary 里写清还没做什么 */
  ready: boolean
  /**
   * 不窗口化的工具：点卡片直接开覆盖层的某个模式。
   *
   * 截屏与录屏都属于这种——它们只要一个选区，**没有"自己的页面"**可言。
   * 整屏截屏不是按钮，是键盘动作（`Ctrl+Alt+S`），所以截屏卡片就是框选（ADR-015 §4）。
   */
  overlay?: 'shot' | 'record'
}

/**
 * 顺序即卡片顺序。**加工具 = 在这里加一条**；要开自己窗口的（像取色），
 * 再去 Rust 的 `tool_service::TOOL_WINDOWS` 加一个窗口——前者决定"怎么开"，
 * 后者决定"开出来多大、叫什么 label"。
 */
export const TOOLS: ToolEntry[] = [
  {
    id: 'color',
    name: '取色',
    summary: '吸管取屏幕颜色；附 26 个世界名色',
    ready: true,
  },
  {
    id: 'shot',
    name: '截屏',
    summary: '框选一块，贴到屏上：可拖、可复制、可存 PNG',
    ready: true,
    overlay: 'shot',
  },
  {
    id: 'record',
    name: '录屏',
    summary: '只框选区：录制本体还没做（要先抓帧，再编码成 MP4）',
    ready: true,
    overlay: 'record',
  },
]
