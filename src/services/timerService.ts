import { invoke } from '@tauri-apps/api/core'

/**
 * 计时状态（ADR-004 §2）。前端**只渲染这里的值**，不缓 `deadlineAt` 做倒计时，
 * 也不自己算 `elapsed / total`——三个派生量由 Rust 在出口算好（§7）。
 *
 * 注意它与**落盘**的 `TimerState` 不是同一个结构：落盘只有时刻 / 计数 / id，
 * 没有一个会随时间变化的值；这里多出来的 `totalSeconds` / `elapsedSeconds` /
 * `remainingSeconds` / `fill` 全部是出口现算的派生量，不写盘。
 */
export type TimerPhase = 'focus' | 'short_break' | 'long_break'
export type TimerStatus = 'idle' | 'running' | 'paused'

export interface TimerView {
  status: TimerStatus
  phase: TimerPhase
  /** UTC 秒；本阶段开始的时刻，`idle` 时为 null */
  startedAt: number | null
  /** UTC 秒；本阶段到期的时刻，是唯一的时间承诺 */
  deadlineAt: number | null
  /** UTC 秒；暂停冻结的那一刻，其余为 null */
  pausedAt: number | null
  /** 本轮累计完整走完的专注数 */
  completedFocusRounds: number
  /** 以下四项是派生量：Rust 出口现算，前端不得自己推 */
  totalSeconds: number
  elapsedSeconds: number
  remainingSeconds: number
  /** 0..1 的已过占比，柱体直接画它 */
  fill: number
  /** 今天完整走完的番茄数，跨天自动归零 */
  todayRounds: number
}

/** 计时配置的形状（ADR-004 §4）。字段含义属于模块，宿主只做搬运。 */
export type ConfigValue = number | string | boolean
export type ConfigValues = Record<string, ConfigValue>

export const TIMER_STATE_CHANGED = 'timer:state-changed'
export const TIMER_TICK = 'timer:tick'
export const TIMER_PHASE_CHANGED = 'timer:phase-changed'

export const getTimerConfig = () => invoke<ConfigValues>('timer_get_config')

export const updateTimerConfig = (config: ConfigValues) =>
  invoke<ConfigValues>('timer_update_config', { config })

export const getTimerState = () => invoke<TimerView>('timer_get_state')

export const startTimer = () => invoke<TimerView>('timer_start')
export const pauseTimer = () => invoke<TimerView>('timer_pause')
export const resumeTimer = () => invoke<TimerView>('timer_resume')
export const stopTimer = () => invoke<TimerView>('timer_stop')
export const skipTimer = () => invoke<TimerView>('timer_skip')
export const resetTimer = () => invoke<TimerView>('timer_reset')

/** 阶段的中文名。术语以 GLOSSARY §2 为准（短休 / 长休，不是"短休息"）。 */
export const PHASE_LABEL: Record<TimerPhase, string> = {
  focus: '专注',
  short_break: '短休',
  long_break: '长休',
}

/**
 * 秒 → `12 分 30 秒` / `1 时 05 分 03 秒`。
 *
 * 不足一小时不写"0 时"：番茄钟最长 120 分钟，绝大多数时候那个 0 只是噪音。
 */
export function formatDuration(totalSeconds: number): string {
  const safe = Math.max(0, Math.round(totalSeconds))
  const hours = Math.floor(safe / 3600)
  const minutes = Math.floor((safe % 3600) / 60)
  const seconds = safe % 60

  if (hours > 0) {
    return `${hours} 时 ${String(minutes).padStart(2, '0')} 分 ${String(seconds).padStart(2, '0')} 秒`
  }
  return `${minutes} 分 ${String(seconds).padStart(2, '0')} 秒`
}

/** UTC 秒 → `2026年11月22日 19:40:12`（本地时区）。 */
export function formatMoment(unixSeconds: number | null): string {
  if (unixSeconds === null) return '—'
  const at = new Date(unixSeconds * 1000)
  const pad = (value: number) => String(value).padStart(2, '0')
  return (
    `${at.getFullYear()}年${at.getMonth() + 1}月${at.getDate()}日 ` +
    `${pad(at.getHours())}:${pad(at.getMinutes())}:${pad(at.getSeconds())}`
  )
}
