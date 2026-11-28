import { invoke } from '@tauri-apps/api/core'

/**
 * 界面度量：虚拟像素缩放 + 两个柱宽。两个窗口都读它，
 * 一次往返换一条真相（不是各问一半，ADR-006 §2）。
 */
export interface UiMetrics {
  /** 虚拟像素的全局缩放（`ui.scale`，ADR-011 §2.2），0.6 – 3.0 */
  scale: number
  /** 起点 / 终点刻度的宽度（vpx），只影响柱条内部的视觉刻度 */
  tickWidth: number
  /** 兜底柱的宽度（vpx），当前贴边那条边的值 */
  guardWidth: number
  /** 当前这条边是否被用户改过；`false` 时设置页显示"默认" */
  guardWidthSet: boolean
  /** 柱体贴哪一圈：`monitor` = 整块屏（含任务栏），`work` = 工作区（避开任务栏） */
  area: 'monitor' | 'work'
}

export const getMetrics = () => invoke<UiMetrics>('ui_get_metrics')

/**
 * 区间与步进，与 Rust `settings_service` 同一口径。
 * 前端只拿它渲染步进器上下限，真正的夹取在 Rust。
 */
export const UI_SCALE_MIN = 0.6
export const UI_SCALE_MAX = 3.0
export const UI_SCALE_STEP = 0.1

export const TICK_WIDTH_MIN = 2
export const TICK_WIDTH_MAX = 6

/**
 * 兜底柱宽度。**下限 0**：0 = 这条边不需要补偿，那条柱不画（ADR-003 §2.4.2）。
 * 不是"0 像素宽的柱"——`bar::columns` 会直接不产出它，否则厚度会算成 0、整条入口消失。
 */
export const GUARD_WIDTH_MIN = 0
export const GUARD_WIDTH_MAX = 12

/** 改全局缩放。窗口物理尺寸会跟着变，宿主重设矩形后广播 `ui:metrics-changed`。 */
export const setScale = (scale: number) => invoke<UiMetrics>('ui_set_scale', { scale })

/** 改起止刻度宽度。只影响柱条内部的视觉刻度。 */
export const setTickWidth = (vpx: number) => invoke<UiMetrics>('ui_set_tick_width', { vpx })

/** 改兜底柱宽度，写当前贴边那一格。 */
export const setGuardWidth = (vpx: number) => invoke<UiMetrics>('ui_set_guard_width', { vpx })

/** 改柱体所贴的边界：整块屏 / 工作区。柱体与面板同一次重排。 */
export const setArea = (area: UiMetrics['area']) => invoke<UiMetrics>('ui_set_area', { area })

/**
 * 面板里的 `--ui-scale`：**不随缩放缩小，只随它放大**（ADR-011 §2.7）。
 *
 * 柱体是图形，调小只是变细；面板是文字，0.6 时字号只剩 7.2 CSS px。
 * Rust 侧的 `panel_factor` 用的是同一个口径，两边必须一致，否则字与窗口尺寸会对不上。
 */
export function panelScale(scale: number): number {
  const safe = Number.isFinite(scale) && scale > 0 ? scale : 1
  return Math.max(1, safe)
}

/** 把缩放写进 CSS 变量。柱窗口直接用 `scale`，面板用 `panelScale`。 */
export function applyScale(scale: number) {
  document.documentElement.style.setProperty('--ui-scale', String(scale))
}
