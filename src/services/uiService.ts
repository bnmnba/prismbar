import { invoke } from '@tauri-apps/api/core'

/** 虚拟像素的全局缩放（`ui.scale`，ADR-011 §2.2）。0.6 – 3.0，默认 1.0。 */
export const getScale = () => invoke<number>('ui_get_scale')
