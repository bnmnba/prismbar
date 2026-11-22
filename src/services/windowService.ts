import { invoke } from '@tauri-apps/api/core'
import type { WindowAnchor } from '../types/anchor'

export const getAnchor = () => invoke<WindowAnchor>('window_get_anchor')

export const setAnchor = (next: WindowAnchor) => invoke<WindowAnchor>('window_set_anchor', { next })

/** 拖动结束：由 Rust 读窗口真实位置吸附到最近边缘，并持久化。 */
export const snapAnchor = () => invoke<WindowAnchor>('window_snap')

/**
 * 开始拖动：Rust 起线程跟着系统光标搬窗口，松手后自己吸附并广播 `bar:anchor-changed`。
 * 前端不要自己算位移——这个窗口从不被激活，Chromium 不会送可靠的鼠标移动事件。
 */
export const beginDrag = () => invoke<void>('window_begin_drag')
