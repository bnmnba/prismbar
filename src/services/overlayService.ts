import { invoke } from '@tauri-apps/api/core'

/**
 * 覆盖层：**取色 / 框选 / 录屏**共用一个铺满虚拟屏的窗口（ADR-017）。
 *
 * 遮屏不在这个窗口里（2026-11-28 修订）：它每块屏一个 `mask-N` 窗口，走 `mask:*` 事件，
 * 见 `views/MaskView.vue`。`'mask'` 仍留在类型里，因为 Rust 的 `Mode` 仍用它表达
 * "覆盖层正被遮屏占着"（此时取色与框选会拒绝）。
 *
 * 前端在这里只做两件事：**报时机**（按下了 / 移动了 / 松开了）与**画**。
 * 坐标一律由 Rust 读 `GetCursorPos` —— 混合 DPI 下用 DOM 坐标必然算错（ADR-017 §3）。
 */
export type OverlayMode = 'pick' | 'shot' | 'record' | 'mask'
export type CloseReason = 'done' | 'cancelled' | 'error'

export const OVERLAY_OPENED = 'overlay:opened'
export const OVERLAY_RECT = 'overlay:rect'
export const OVERLAY_CLOSED = 'overlay:closed'
export const RECORD_REGION = 'record:region'

export interface OverlayOpened {
  mode: OverlayMode
}

export interface OverlayClosed {
  reason: CloseReason
}

/** 选区，**相对覆盖窗口的 CSS 像素**：Rust 已换算好，前端不碰 DPI。 */
export interface OverlayRect {
  x: number
  y: number
  width: number
  height: number
}

/** 录屏区域（全局物理坐标）。录制本体没做，这条只用来让界面说清楚。 */
export interface RecordRegion {
  x: number
  y: number
  width: number
  height: number
}

/** 打开覆盖层。立即返回，铺好之后靠 `overlay:opened` 通知。 */
export const beginOverlay = (mode: OverlayMode) => invoke<void>('overlay_begin', { mode })

/** 当前覆盖层的模式；没开着返回 `null`。窗口挂载时调一次（事件可能早于页面加载）。 */
export const getOverlayState = () => invoke<OverlayMode | null>('overlay_state')

/**
 * 只报鼠标时机，**不传坐标**。
 *
 * 取色在 `down` 那一刻就完成（Rust 那边直接读像素并收起），所以这条调用的返回
 * 只是"收到了"，结果走事件。
 */
export const overlayPointer = (stage: 'down' | 'move' | 'up') =>
  invoke<void>('overlay_pointer', { stage })

/** 确认选区（`shot` / `record`）。抓帧要等一帧，返回时结果事件可能刚到。 */
export const confirmOverlay = () => invoke<void>('overlay_confirm')

/** 取消，等价 Esc。 */
export const cancelOverlay = () => invoke<void>('overlay_cancel')
