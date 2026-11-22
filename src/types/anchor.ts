/** 与 Rust `models::anchor::WindowAnchor` 一一对应（serde camelCase）。 */
export type BarEdge = 'left' | 'right' | 'top' | 'bottom'
export type BarLabel = 'none' | 'minutes'

export interface WindowAnchor {
  edge: BarEdge
  /** 沿边位置 0..1，0.5 = 居中 */
  offsetRatio: number
  /** null = 主显示器 */
  monitorId: string | null
  /** 可见厚度（逻辑像素） */
  thickness: number
  /** 内侧留白（逻辑像素），硬上限 4 */
  padIn: number
  /** 两端留白（逻辑像素） */
  padAlong: number
  label: BarLabel
}
