import { computed } from 'vue'
import type { TimerPhase } from '../types/timer'

export interface BarSource {
  remainingSeconds: number
  totalSeconds: number
  phase: TimerPhase
  paused: boolean
}

/**
 * 柱体只消费两个派生化（AGENTS.md §5）：
 * - `ratio` 决定柱高
 * - `phase` 决定颜色与端头
 * 这里不持有任何计时真相，入参由 Rust 的 TimerState 提供。
 */
export function useBar(source: () => BarSource) {
  const ratio = computed(() => {
    const { remainingSeconds, totalSeconds } = source()
    if (!Number.isFinite(totalSeconds) || totalSeconds <= 0) return 0
    return Math.min(1, Math.max(0, remainingSeconds / totalSeconds))
  })

  const minutes = computed(() => Math.max(1, Math.ceil(source().remainingSeconds / 60)))

  return {
    ratio,
    minutes,
    phase: computed(() => source().phase),
    paused: computed(() => source().paused),
  }
}
