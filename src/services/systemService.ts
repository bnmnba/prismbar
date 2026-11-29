import { invoke } from '@tauri-apps/api/core'
import type { Lang } from '../i18n'

/** M0 冒烟命令，只用于验证前端 → Rust 通路。 */
export const appPing = (name: string) => invoke<string>('app_ping', { name })

/** 界面语言变了（ADR-020 §4）。载荷是 `zh` / `en`，广播给所有窗口。 */
export const APP_LANGUAGE_CHANGED = 'app:language-changed'

/** 当前生效的语言：用户选过就是存档里那个，没选过就是按系统语言探测出来的那个。 */
export const getLanguage = () => invoke<Lang>('app_get_language')

/** 换语言。落盘由 Rust 做，返回值是最终生效的那个；认不出的取值会报错。 */
export const setLanguage = (lang: Lang) => invoke<Lang>('app_set_language', { lang })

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
