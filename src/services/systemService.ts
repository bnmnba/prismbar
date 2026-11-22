import { invoke } from '@tauri-apps/api/core'

/** M0 冒烟命令，只用于验证前端 → Rust 通路。 */
export const appPing = (name: string) => invoke<string>('app_ping', { name })
