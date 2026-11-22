import { invoke } from '@tauri-apps/api/core'

/** M0 冒烟命令，只用于验证前端 → Rust 通路。 */
export const appPing = (name: string) => invoke<string>('app_ping', { name })

/**
 * 退出整个应用（不是收起面板）。「我的」页的退出按钮走这里。
 *
 * 前端没有能结束进程的 API：面板的 `close()` 只是关窗口，柱窗口还在。
 */
export const exitApp = () => invoke<void>('app_exit')

/** 开机启动项的状态。`available: false` = 这个构建不开放写入（开发构建）。 */
export interface AutostartState {
  enabled: boolean
  available: boolean
}

export const getAutostart = () => invoke<AutostartState>('app_get_autostart')

/** 开或关开机启动，返回写入后的真实状态。 */
export const setAutostart = (enabled: boolean) =>
  invoke<AutostartState>('app_set_autostart', { enabled })
