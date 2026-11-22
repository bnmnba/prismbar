import { invoke } from '@tauri-apps/api/core'

/**
 * 左键柱体：没开就开并切到该模块，已开就收起。
 * 返回面板现在是否可见——不要把「开/关」这份状态存两处。
 */
export const togglePanel = (module?: string | null) =>
  invoke<boolean>('panel_toggle', { module: module ?? null })

export const closePanel = () => invoke<void>('panel_close')

/** 取走「打开时想切到哪个模块」。面板挂载时调一次（首次创建时广播会丢）。 */
export const takePanelRequest = () => invoke<string | null>('panel_request')
