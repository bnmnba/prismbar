import { invoke } from '@tauri-apps/api/core'

/**
 * 工具窗口的开关（ADR-015 §2）。只有取色有窗口——它要盖在别的程序上看颜色、
 * 要一页色卡。截屏与录屏走覆盖层，不经过这里。
 */

/** 打开一个工具窗口。已经开着就摆回柱体内侧并抬到前面，不重建页面。 */
export const openTool = (id: string) => invoke<void>('tool_open', { id })

/** 收起**调用它的**那个工具窗口（工具窗口标题栏的 ×）。 */
export const closeTool = () => invoke<void>('tool_close')

// ---------------------------------------------------------------------------
// 取色
// ---------------------------------------------------------------------------

export const COLOR_PICKED = 'color:picked'
export const PICK_CANCELLED = 'color:pick-cancelled'

export interface PickedColor {
  /** `#RRGGBB` */
  hex: string
}

// 取色的入口是覆盖层的 `pick` 模式：`beginOverlay('pick')`（services/overlayService.ts）。
// 结果仍走上面两条事件——取到的那一下由 Rust 读像素，取色窗口只负责显示与复制。

/** 复制一个颜色。Rust 只收 `#RRGGBB`，格式不对会报错而不是把错串放进剪贴板。 */
export const copyHex = (hex: string) => invoke<void>('color_copy_hex', { hex })

// ---------------------------------------------------------------------------
// 截屏
// ---------------------------------------------------------------------------

export const SHOT_TAKEN = 'shot:taken'
/** 抓帧或两条去向都失败，载荷是一句文案（面板照实写）。 */
export const SHOT_FAILED = 'shot:failed'

/** 一次截屏的结果：两条去向各自是否成功（只成一条时界面要说清是哪一条）。 */
export interface ShotResult {
  width: number
  height: number
  /** PNG 的绝对路径；`null` = 没存成 */
  file: string | null
  /** 是否真的进了剪贴板 */
  copied: boolean
}

export interface HotkeyState {
  label: string
  /** `false` = 组合键被别的程序占着，界面上要说明 */
  registered: boolean
}

export const getShotHotkey = () => invoke<HotkeyState>('shot_hotkey')
