import { invoke } from '@tauri-apps/api/core'
import type { WindowAnchor } from '../types/anchor'
import type { BarLayout } from '../types/layout'

export const getAnchor = () => invoke<WindowAnchor>('window_get_anchor')

export const setAnchor = (next: WindowAnchor) => invoke<WindowAnchor>('window_set_anchor', { next })

/** 拖动结束：由 Rust 读窗口真实位置吸附到最近边缘，并持久化。 */
export const snapAnchor = () => invoke<WindowAnchor>('window_snap')

/**
 * 按下：之后整条链路都在 Rust 里跑——跟着系统光标搬窗口、松手吸附，
 * 没移动就是一次点击（`bar:pointer`）。
 *
 * 前端不能自己算：柱窗口从不被激活，Chromium 只送来 `pointerdown`，
 * 移动与 `pointerup` 都不可靠（ADR-003 §2.3）。
 */
export const pointerDown = (button: 'left' | 'right') =>
  invoke<void>('window_pointer_down', { button })

/**
 * 告诉宿主当前有几条柱、各多宽、起点要留多长的透明区。
 *
 * 窗口厚度（`Σ 柱宽 + 让位`）由 Rust 派生后重设窗口，返回夹过之后的布局——
 * 宽度或让位越界时以返回值为准（ADR-011 §2.3 / ADR-003 §2.2）。
 */
export const setLayout = (widths: number[], lead: number) =>
  invoke<BarLayout>('bar_set_layout', { widths, lead })
