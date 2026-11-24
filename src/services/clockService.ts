/**
 * 计时（ADR-013）：一件事一个**起点** + 一个**周期**（可以是空的）。
 *
 * 落盘只有这两件事；目标时刻、读数、剩余、柱体的已过占比全是派生量，用 `Date.now()` 现算
 * ——存下来只会随时间变旧（ADR-004 §2.1 的同一个约束）。
 *
 * 「正计时 / 倒计时」不是两种条目：同一个目标，在未来读"还有…"，过去了读"已过…"。
 * 周期空着就是**无限倒计时**：没有终点，只有"已过多久"，画不出比例也就不能上柱。
 * 所以这里没有方向字段，也没有第二条渲染路径。
 */
import { invoke } from '@tauri-apps/api/core'
import { formatSpan } from './format'

export interface ClockItem {
  id: string
  title: string
  /** 起点（UTC 秒）：这一轮从哪一刻开始算 */
  startedAt: number
  /** 周期（秒）：柱体的分母，也是「⟲ 重开一轮」的长度；`null` = 没有终点 */
  durationSeconds: number | null
}

export interface ClockBoard {
  items: ClockItem[]
  /** 哪一条上柱；null = 柱体上不显示计时 */
  barId: string | null
}

/**
 * 周期单位。
 *
 * 月与年按**日历**折算（11 月 24 日 + 1 月 = 12 月 24 日），不是固定 30 / 365 天：
 * "一个月后"是日历上那句话，换算成秒只是柱体的分母。
 */
export type ClockUnit = 'second' | 'minute' | 'hour' | 'day' | 'month' | 'year'

/** 表单里的单位顺序：从短到长，与读数「秒分时天月年」的语感一致。 */
export const CLOCK_UNITS: readonly { key: ClockUnit; label: string }[] = [
  { key: 'second', label: '秒' },
  { key: 'minute', label: '分' },
  { key: 'hour', label: '时' },
  { key: 'day', label: '天' },
  { key: 'month', label: '月' },
  { key: 'year', label: '年' },
]

/** 计时数据变了（上柱、起点、增删）。柱窗口据此重排。 */
export const CLOCK_CHANGED = 'clock:changed'

const MS_DAY = 86_400_000
/** 临近的上限：周期的五分之一与它取小。 */
const NEAR_CAP_MS = 3 * MS_DAY

/**
 * 一轮的合法范围（秒），与 Rust 的 `CLOCK_DURATION_MIN/MAX` 同一口径。
 *
 * 表单允许小数（3.5 时 = 90 分），但落盘的仍是整数秒，所以这里比的是**折算之后**的秒数：
 * 「0.4 秒」四舍五入成 0 秒不是"很短的一轮"，是没有周期。
 */
export const CLOCK_PERIOD_MIN = 1
export const CLOCK_PERIOD_MAX = 10 * 365 * 24 * 3600

export function emptyClockBoard(): ClockBoard {
  return { items: [], barId: null }
}

export const getClockBoard = () => invoke<ClockBoard>('clock_get')

/** 整份写回；返回归一化之后的那份（标题截断、barId 校验都由 Rust 做）。 */
export const saveClockBoard = (board: ClockBoard) =>
  invoke<ClockBoard>('clock_save', { board })

/** `now` 加一个周期 → 目标时刻。 */
export function targetOf(nowMs: number, value: number, unit: ClockUnit): number {
  switch (unit) {
    case 'second':
      return nowMs + value * 1_000
    case 'minute':
      return nowMs + value * 60_000
    case 'hour':
      return nowMs + value * 3_600_000
    case 'day':
      return nowMs + value * MS_DAY
    case 'month':
      return addMonths(nowMs, value)
    case 'year':
      return addMonths(nowMs, value * 12)
  }
}

/**
 * 加月并夹到目标月的最后一天：1 月 31 日 + 1 月是 2 月 28 日，不是 3 月 3 日。
 *
 * 直接 `setMonth` 会让 2 月 31 日溢出到 3 月，那个目标时刻看起来就像算错了。
 *
 * 小数月分两段走：整数部分按日历、小数部分按**到达那个月的实际天数**折算
 * （1.5 月 = 1 月 + 那个月的一半天数）。不能拿 30 天乘——那正是这里刻意不用的写法。
 */
function addMonths(ms: number, months: number): number {
  const whole = Math.trunc(months)
  const from = new Date(ms)
  const day = from.getDate()
  const moved = new Date(ms)
  moved.setDate(1)
  moved.setMonth(moved.getMonth() + whole)
  const lastDay = new Date(moved.getFullYear(), moved.getMonth() + 1, 0).getDate()
  moved.setDate(Math.min(day, lastDay))

  const fraction = months - whole
  if (fraction === 0) return moved.getTime()

  const daysInMonth = new Date(moved.getFullYear(), moved.getMonth() + 1, 0).getDate()
  return moved.getTime() + fraction * daysInMonth * MS_DAY
}

/** 一条计时的目标时刻（毫秒）；没有周期就没有终点，回 `null`。 */
export function targetOfItem(item: ClockItem): number | null {
  if (item.durationSeconds === null) return null
  return (item.startedAt + item.durationSeconds) * 1_000
}

/**
 * 秒 → 编辑框里的「数值 + 单位」。只回填**定长单位**（天 / 时 / 分 / 秒）。
 *
 * 月、年按日历算："30 天"读成"1 月"，下个月再算就可能是 31 天——往返一次就改了周期，
 * 而编辑框只是拿来显示已经存下的那个数。
 *
 * 小数也照写：输入过「1.5 天」就回填 `1.5 天`，不改写成「36 时」。两者等值，但前者是
 * 他刚才打的那句话；只要乘回去正好等于存下的秒数（最多两位小数），就优先用大单位。
 */
export function splitPeriod(seconds: number): { value: number; unit: ClockUnit } {
  const steps: readonly { unit: ClockUnit; size: number }[] = [
    { unit: 'day', size: 86_400 },
    { unit: 'hour', size: 3_600 },
    { unit: 'minute', size: 60 },
  ]

  for (const step of steps) {
    if (seconds < step.size) continue
    if (seconds % step.size === 0) return { value: seconds / step.size, unit: step.unit }

    const value = Math.round((seconds / step.size) * 100) / 100
    // 乘回去必须还是那个秒数：100 秒写「1.67 分」等于显示了一个不等的数
    if (Math.abs(value * step.size - seconds) < 1e-6) return { value, unit: step.unit }
  }
  return { value: seconds, unit: 'second' }
}

export interface ClockReading {
  /** 一句话读数：`还有 3 天 2 时` / `已过 5 时 20 分` */
  text: string
  /** 已过占比 0..1（分母是这一轮的周期）；没有周期恒为 0 */
  fill: number
  /** 快到了：剩下的不到这一轮的五分之一，且不超过三天 */
  near: boolean
  /** 已过目标时刻：柱体满格并转红 */
  overdue: boolean
}

function clamp01(value: number): number {
  if (!Number.isFinite(value)) return 0
  return Math.min(1, Math.max(0, value))
}

/** 按此刻算一条计时的读数。`nowMs` 由调用方给（面板每秒刷新一次）。 */
export function readClock(item: ClockItem, nowMs: number): ClockReading {
  const elapsedMs = nowMs - item.startedAt * 1_000

  // 没有周期 = 没有终点：只有"已过多久"，永远不会到点，也就永远不会满格
  if (item.durationSeconds === null) {
    return { text: `已过 ${formatSpan(elapsedMs)}`, fill: 0, near: false, overdue: false }
  }

  const totalMs = item.durationSeconds * 1_000
  const remainMs = totalMs - elapsedMs

  if (remainMs <= 0) {
    // 超过目标不清零、不回卷：用户要读的正是"已经超了多久"
    return { text: `已过 ${formatSpan(-remainMs)}`, fill: 1, near: false, overdue: true }
  }

  return {
    text: `还有 ${formatSpan(remainMs)}`,
    // 起点被推到此刻之后（只有系统时间被往回调才可能）会让已过为负，夹到 0
    fill: clamp01(elapsedMs / totalMs),
    // 原先是固定三天，25 分钟的一轮会一直亮着；改成"最后五分之一"，
    // 长期目标仍以三天为界，短期任务看的是自己那几分钟
    near: remainMs <= Math.min(NEAR_CAP_MS, totalMs / 5),
    overdue: false,
  }
}

/** 上柱的那一条；`null` = 没有条目上柱（柱体上那条柱不存在）。 */
export function barItemOf(board: ClockBoard): ClockItem | null {
  if (board.barId === null) return null
  return board.items.find((item) => item.id === board.barId) ?? null
}

/** 柱体此刻该画什么；`null` = 没有上柱条目，那条柱根本不存在。 */
export interface ClockBarState {
  fill: number
  overdue: boolean
}

export function barStateOf(board: ClockBoard, nowMs: number): ClockBarState | null {
  const item = barItemOf(board)
  // 没有周期就只有"已过多久"，画不出比例：柱体上不该出现一条永远空着的柱
  if (item === null || item.durationSeconds === null) return null

  const reading = readClock(item, nowMs)
  return { fill: reading.fill, overdue: reading.overdue }
}
