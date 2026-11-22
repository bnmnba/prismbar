/**
 * 当前有哪些柱、各自多宽。与 Rust `models::layout::BarLayout` 对应。
 * **派生量，不落盘**：它随模块列表变化（ADR-011 §3）。
 */
export interface BarLayout {
  /** 每条柱的宽度（vpx），顺序 = 模块在面板里的顺序 */
  widths: number[]
}
