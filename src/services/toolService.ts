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

/** 框选截屏没做成（抓帧失败、贴图窗口建不起来），载荷是一句文案（面板照实写）。 */
export const SHOT_FAILED = 'shot:failed'

/**
 * 快捷键的当前状态。`label` 为空 = 未设置（用户取消）；
 * 有 label 而 `registered: false` = 被别的程序占着。
 */
export interface HotkeyState {
  label: string | null
  registered: boolean
}

/** 一次快捷键组合。修饰键里要有 Ctrl、Alt 或 Win 至少一个；`vk` 是 Win32 虚拟键码。 */
export interface HotkeyCombo {
  ctrl: boolean
  alt: boolean
  shift: boolean
  win: boolean
  vk: number
}

export const getShotHotkey = () => invoke<HotkeyState>('shot_hotkey')

/** 改或取消快捷键（`null` = 取消）。返回值是注册后的最终状态，直接回填。 */
export const setShotHotkey = (combo: HotkeyCombo | null) =>
  invoke<HotkeyState>('shot_hotkey_set', { combo: combo ?? null })
