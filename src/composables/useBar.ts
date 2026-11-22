import { computed } from 'vue'
import type { BarSpec } from '../types/bar'

/**
 * 柱体只消费两个派生化（ADR-004 §7）：`fill` 决定柱高、阶段决定颜色。
 * 这里不持有任何计时真相——spec 由模块提供，模块的真相来自 Rust。
 * （原先的 `fill = remaining / total` 已按 ADR-003 §2.3 改为已过比例。）
 */
export function useBar(spec: () => BarSpec) {
  const fill = computed(() => spec().fill.value)

  return {
    fill,
    minutes: computed(() => {
      const label = spec().label
      return label === null ? null : Math.max(1, Math.round(label.value))
    }),
    phase: computed(() => spec().phase),
    paused: computed(() => spec().paused),
  }
}
