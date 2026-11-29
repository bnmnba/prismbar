import { t } from '../../i18n'

/**
 * 工具箱里的工具（ADR-015）。
 *
 * 这里只写「有哪些工具、叫什么、现在能不能开」：窗口尺寸在 Rust 的 `tool_service`
 * （窗口几何是系统副作用），卡片外观在页面里。
 *
 * 名字与说明存的是**键**而不是句子（ADR-020 §3.1）：这个数组在模块加载时求值一次，
 * 存句子的话切语言不会跟着变。
 */
export interface ToolEntry {
  id: string
  nameKey: string
  summaryKey: string
  /** `false` = 卡片可见但不可点，summary 里写清还没做什么 */
  ready: boolean
  /**
   * 不窗口化的工具：点卡片直接开覆盖层的某个模式。
   *
   * 截屏与录屏都属于这种——它们只要一个选区，**没有"自己的页面"**可言。
   * 快捷键（默认 `Ctrl+Alt+S`，可改可取消）拉的也是同一种框选（ADR-015 §4）。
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
    nameKey: 'tools.color.name',
    summaryKey: 'tools.color.summary',
    ready: true,
  },
  {
    id: 'shot',
    nameKey: 'tools.shot.name',
    summaryKey: 'tools.shot.summary',
    ready: true,
    overlay: 'shot',
  },
  {
    id: 'record',
    nameKey: 'tools.record.name',
    summaryKey: 'tools.record.summary',
    ready: true,
    overlay: 'record',
  },
]

/** 卡片的标题。 */
export const toolName = (tool: ToolEntry) => t(tool.nameKey)

/** 卡片下面那行说明。 */
export const toolSummary = (tool: ToolEntry) => t(tool.summaryKey)
