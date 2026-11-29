import { invoke } from '@tauri-apps/api/core'
import { t } from '../i18n'

/**
 * 计时状态（ADR-004 §2）。前端**只渲染这里的值**，不缓任何时刻做倒计时，
 * 也不自己算 `elapsed / total`——派生量由 Rust 在出口算好（§7）。
 *
 * 注意它与**落盘**的 `TimerState` 不是同一个结构：落盘是 `phase` / `total` /
 * `lastStart` / `accumulated` / `completedFocusRounds` / `currentSessionId` 六个字段，
 * 没有一个会随时间流逝而变化。这里的 `status` 是派生的（`total == 0` /
 * `lastStart` 有值 / 其余），`totalSeconds` 以下全是出口现算的派生量，都不写盘。
 */
export type TimerPhase = 'focus' | 'short_break' | 'long_break'
export type TimerStatus = 'idle' | 'running' | 'paused'

export interface TimerView {
  /** 派生量：没开始 / 在跑 / 停着。界面不区分"没开始"与"暂停"（ADR-004 §2.1） */
  status: TimerStatus
  phase: TimerPhase
  /** 本轮累计完整走完的专注数 */
  completedFocusRounds: number
  /** 以下五项是派生量：Rust 出口现算，前端不得自己推 */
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

/**
 * 阶段名。术语以 GLOSSARY §2 为准（短休 / 长休，不是"短休息"）。
 *
 * 做成函数而不是常量表：常量表在模块加载时就定死了语言，切语言不会重算（ADR-020 §3.1）。
 */
export function phaseLabel(phase: TimerPhase): string {
  return t(PHASE_KEY[phase])
}

const PHASE_KEY: Record<TimerPhase, string> = {
  focus: 'phase.focus',
  short_break: 'phase.short',
  long_break: 'phase.long',
}
