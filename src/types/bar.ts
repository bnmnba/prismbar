import type { TimerPhase } from './timer'

/**
 * 填充色来源：跟随阶段色、没有阶段时的固定灰，或计时柱自己的色（ADR-003 §2.2）。
 *
 * `deadline` 是第三个来源而不是第四个阶段：同一个色相还要能表达"暂停"，
 * 而"到某时刻还有多久"与专注/休息不是同一件事——它有自己的时间尺度。
 * `overdue` 只属于计时柱：已过目标时刻，柱体满格并转红（ADR-013 §3.5）。
 */
export type BarColor = 'phase' | 'idle' | 'deadline' | 'overdue'

export interface BarFill {
  /** 已完成比例 0..1（不是剩余比例，ADR-003 §2.5）。 */
  value: number
  color: BarColor
}

/** 柱内一条更细的分段，用来表达"第二个指标"（ADR-003 §2.5 的 `edge-strip`）。 */
export interface BarEdgeStrip {
  type: 'edge-strip'
  /** 0..1 */
  value: number
  /** 宽度（vpx），1–2 */
  width?: number
}

/** V0.1 只实现 edge-strip；`frame` 等真有模块需要时再加，未知层静默忽略。 */
export type BarLayer = BarEdgeStrip

/** 一个模块推给它那条柱的全部内容。声明式，不能带 HTML（ADR-003 §2.5）。 */
export interface BarSpec {
  version: 2
  /** 这条柱属于哪个模块（模块 id）。 */
  module: string
  fill: BarFill
  layers: BarLayer[]
  phase: TimerPhase
  paused: boolean
  /**
   * 现在按一下就会开始/继续（未开始或暂停）。宿主据此把**起点刻度**画成尖朝内的三角，
   * 表示进度将从这里开始增长。与 `paused` 分开：`paused` 决定填充色，这个决定刻度形状。
   */
  startable?: boolean
  /** 单调递增；未变化时宿主可丢弃（4Hz 限流用）。 */
  revision: number
}

/**
 * 柱体里的一条柱：宽度 + 它自己的 spec。
 * 宽度由模块声明（ADR-011 §2.3），用户可在该模块设置里改。
 */
export interface BarColumn {
  /** 柱宽（vpx），2–12 */
  width: number
  spec: BarSpec
}
