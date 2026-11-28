/**
 * 当前有哪些柱、各自多宽。与 Rust `models::layout::BarLayout` 对应。
 * **派生量，不落盘**：它随模块列表变化（ADR-011 §3）。
 */
export interface BarLayout {
  /** 每条柱的宽度（vpx），顺序 = 模块在面板里的顺序 */
  widths: number[]
  /**
   * 起点让位（vpx）：起点刻度要放等边三角时，窗口沿边在起点端多长出一段透明区，
   * 三角站在那里，柱的长度不变（ADR-003 §2.2）。0 = 这一帧不需要。
   */
  lead: number
}
