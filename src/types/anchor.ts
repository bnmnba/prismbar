/** 与 Rust `models::anchor::WindowAnchor` 一一对应（serde camelCase）。 */
export type BarEdge = 'left' | 'right' | 'top' | 'bottom'

export interface WindowAnchor {
  /** 最近的一条边；方向由它决定，不由宽高比推导（ADR-011 §2.4） */
  edge: BarEdge
  /** 沿边位置 0..1，0.5 = 居中 */
  offsetRatio: number
  /** 离该边的距离（vpx），0 = 贴边；> 0 = 浮动 */
  inset: number
  /** null = 主显示器 */
  monitorId: string | null
  /** 沿边长度（vpx），唯一需要用户调的尺寸 */
  length: number
}

/** 竖向 = 柱条竖直、多条柱横向并排。 */
export function isVertical(edge: BarEdge): boolean {
  return edge === 'left' || edge === 'right'
}
