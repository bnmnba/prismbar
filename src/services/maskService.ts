import { invoke } from '@tauri-apps/api/core'

/**
 * 一次遮屏（ADR-004 §4）。三个时刻都由 Rust 给，前端只做两件事：
 * 按当前时刻算"还剩几秒"、按解锁时刻决定按钮能不能点。
 *
 * **不做本地累减**：`remaining--` 这种写法一旦掉帧或标签页被节流就会偏，
 * 而剩余时间本来就是 `untilAt - now`（与 ADR-004 §2.1 同一口径）。
 */
export interface MaskView {
  /** UTC 秒；这次遮屏开始的时刻，画进度条用 */
  startedAt: number
  /** UTC 秒；遮屏结束的时刻 */
  untilAt: number
  /** UTC 秒；从这一刻起可以提前结束 */
  unlockAt: number
  /** 这一次是否允许提前结束 */
  unlockable: boolean
}

export const MASK_SHOWN = 'mask:shown'
export const MASK_HIDDEN = 'mask:hidden'

/** 当前这次遮屏；没有就返回 null。遮屏窗口挂载时调一次（事件可能早于窗口加载）。 */
export const getMaskState = () => invoke<MaskView | null>('mask_state')

/** 提前结束。还没到解锁时刻时 Rust 会拒绝并带回原因。 */
export const dismissMask = () => invoke<void>('mask_dismiss')

/** 距离某个 UTC 秒还有几秒；已经过去就是 0。`nowSeconds` 由调用方传入，便于跟渲染节拍对齐。 */
export function secondsUntil(unixSeconds: number, nowSeconds = Date.now() / 1000): number {
  return Math.max(0, Math.ceil(unixSeconds - nowSeconds))
}

/** 一个区间里的进度 0..1：`elapsed / total`，两端都按时刻算。 */
export function progressBetween(
  startedAt: number,
  untilAt: number,
  nowSeconds = Date.now() / 1000,
): number {
  const total = untilAt - startedAt
  if (total <= 0) return 1
  return Math.min(1, Math.max(0, (nowSeconds - startedAt) / total))
}
