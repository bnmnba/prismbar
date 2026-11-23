/**
 * 计时（ADR-013）：一件事一个目标时刻。
 *
 * 落盘只有**锚点时刻与这一轮的时长**；读数、剩余、柱体的已过占比全是派生量，
 * 用 `Date.now()` 现算——存下来只会随时间变旧（ADR-004 §2.1 的同一个约束）。
 */
import { invoke } from '@tauri-apps/api/core'
import { formatSpan } from './format'

/** 正计时：锚点是起点（"距上次做这件事过了多久"）。倒计时：锚点是终点。 */
export type ClockDirection = 'since' | 'until'

export interface ClockItem {
  id: string
  title: string
  /** 锚点时刻（UTC 秒） */
  anchorAt: number
  direction: ClockDirection
  /** 倒计时的这一轮时长（秒）；**正计时恒为 null**，它没有总长 */
  durationSeconds: number | null
}

export interface ClockBoard {
  items: ClockItem[]
  /** 哪一条上柱；null = 柱体上不显示计时 */
  barId: string | null
}

/** 计时数据变了（上柱、锚点、增删）。柱窗口据此重排。 */
export const CLOCK_CHANGED = 'clock:changed'

const MS_DAY = 86_400_000
/** 倒计时进入三天的门槛：面板里高亮，提醒"快到了"。 */
const NEAR_MS = 3 * MS_DAY

export function emptyClockBoard(): ClockBoard {
  return { items: [], barId: null }
}

export const getClockBoard = () => invoke<ClockBoard>('clock_get')

/** 整份写回；返回归一化之后的那份（标题截断、barId 校验都由 Rust 做）。 */
export const saveClockBoard = (board: ClockBoard) =>
  invoke<ClockBoard>('clock_save', { board })

export interface ClockReading {
  /** 一句话读数：`还有 3 天 2 时` / `已过 5 时 20 分` */
  text: string
  /** 倒计时的已过占比 0..1；正计时为 null（它没有总长，画不出比例） */
  fill: number | null
  /** 倒计时进入三天内：高亮 */
  near: boolean
  /** 倒计时已过目标时刻 */
  overdue: boolean
}

function clamp01(value: number): number {
  if (!Number.isFinite(value)) return 0
  return Math.min(1, Math.max(0, value))
}

/** 按此刻算一条计时的读数。`nowMs` 由调用方给（面板每秒刷新一次）。 */
export function readClock(item: ClockItem, nowMs: number): ClockReading {
  const anchorMs = item.anchorAt * 1000

  if (item.direction === 'since') {
    return {
      text: `已过 ${formatElapsed(nowMs - anchorMs)}`,
      fill: null,
      near: false,
      overdue: false,
    }
  }

  const remain = anchorMs - nowMs
  const total = (item.durationSeconds ?? 0) * 1000

  if (remain > 0) {
    return {
      text: `还有 ${formatElapsed(remain)}`,
      // 总长为 0 不该出现（Rust 会拒），真到了这里也只是"画不出比例"，不是崩溃
      fill: total > 0 ? clamp01(1 - remain / total) : 0,
      near: remain <= NEAR_MS,
      overdue: false,
    }
  }

  return { text: `已过 ${formatElapsed(-remain)}`, fill: 1, near: false, overdue: true }
}

/** 负跨度（时钟被往回调过）按 0 算：读数不显示"-3 分"。 */
function formatElapsed(ms: number): string {
  return formatSpan(Math.max(0, ms))
}

/**
 * 上柱的那一条。只有倒计时能上柱：柱体画的是"已过 ÷ 总长"，
 * 正计时没有总长，画出来会是一条永远满格或永远空着的假柱（ADR-013 §3）。
 */
export function barItemOf(board: ClockBoard): ClockItem | null {
  if (board.barId === null) return null
  return (
    board.items.find((item) => item.id === board.barId && item.direction === 'until') ?? null
  )
}

/** 柱体的填充 0..1；没有上柱条目时为 null（那条柱根本不存在）。 */
export function barFillOf(board: ClockBoard, nowMs: number): number | null {
  const item = barItemOf(board)
  if (item === null) return null
  return readClock(item, nowMs).fill
}
