import { invoke } from '@tauri-apps/api/core'

/**
 * 贴图：框选下来的那一块，变成屏上一张能拖的图片（ADR-015 §4.1）。
 *
 * 每张贴图是一个独立窗口（label `pin-N`），像素留在 Rust 的内存里——
 * 直到用户按下「保存」才写盘，「复制」才进剪贴板。所以这两件事的成败
 * 都回在这张图上，不经过面板。
 */

/** 贴出来了。载荷只有尺寸，给面板那页说一句"刚才那块有多大"。 */
export const SHOT_PINNED = 'shot:pinned'

export interface Pinned {
  width: number
  height: number
}

/** 标题栏在图的哪一侧：选区贴着屏幕顶、上方放不下一条栏时，落到下方。 */
export type PinSide = 'top' | 'bottom'

export interface PinLayout {
  side: PinSide
  /** 标题栏高度（CSS px），页面当 `--band` 用。 */
  band: number
}

/**
 * 这张贴图的排版：带在哪侧、多高。
 *
 * 窗口比图高一条标题栏，栏放在上方还是下方要问显示器几何（Rust 才知道）。
 * 页面**先问这个再报 `ready`**，否则第一帧会把按钮排在图上。
 */
export const pinLayout = (label: string) => invoke<PinLayout>('pin_layout', { label })

/**
 * 这张贴图的像素字节：32 位 BMP，不压缩、不用 PNG。
 *
 * `Capture` 的 BGRA 行序就是 BMP 的排布，Rust 那边只贴一个文件头，页面拿到 `ArrayBuffer`
 * 直接包成 blob 给 `<img>`。走 PNG 要为一次显示先压一遍（1200×800 实测 1.16 秒）
 * 再让浏览器解回来，那正是贴图出来慢的全部原因。
 */
export const pinImage = (label: string) => invoke<ArrayBuffer>('pin_image', { label })

/** 页面画好了：让 Rust 把窗口显示出来。显示但不激活——贴图不该抢前台。 */
export const pinReady = (label: string) => invoke<void>('pin_ready', { label })

/** 复制到剪贴板（24 位 DIB，粘到任何程序都认）。 */
export const pinCopy = (label: string) => invoke<void>('pin_copy', { label })

/** 存成 `图片\Prismbar\截屏-<本地时间>.png`，返回绝对路径。 */
export const pinSave = (label: string) => invoke<string>('pin_save', { label })

/** 关掉这张贴图：窗口与像素一起消失。 */
export const pinClose = (label: string) => invoke<void>('pin_close', { label })
