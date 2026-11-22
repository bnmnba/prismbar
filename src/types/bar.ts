import type { TimerPhase } from './timer'

/** 填充色来源：跟随阶段色，或未占柱时的固定灰。 */
export type BarColor = 'phase' | 'idle'

export interface BarFill {
  /** 已完成比例 0..1（不是剩余比例，ADR-003 §2.3）。 */
  value: number
  color: BarColor
}

/** 内侧细进度柱：给模块表达"第二个指标"用（ADR-003 §2.3 的 `edge-strip`）。 */
export interface BarEdgeStrip {
  type: 'edge-strip'
  /** `in` = 屏幕内侧，`out` = 屏幕边缘侧。 */
  side: 'in' | 'out'
  /** 0..1 */
  value: number
  /** 宽度（逻辑像素），缺省 3 */
  width?: number
}

export type BarLayer = BarEdgeStrip

export interface BarLabel {
  kind: 'minutes'
  /** 展示用的分钟数，由模块算好；宿主只负责排版。 */
  value: number
}

/** 模块推给柱体的全部内容。声明式，不能带 HTML（ADR-003 §2.3）。 */
export interface BarSpec {
  version: 1
  /** 占柱模块 id；空字符串 = 未占柱，宿主渲染固定灰块。 */
  owner: string
  fill: BarFill
  layers: BarLayer[]
  label: BarLabel | null
  phase: TimerPhase
  paused: boolean
  /** 单调递增，未变化时宿主可丢弃（4Hz 限流用）。 */
  revision: number
}
