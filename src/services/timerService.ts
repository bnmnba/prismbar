import { invoke } from '@tauri-apps/api/core'

/**
 * 计时配置的形状（ADR-004 §4）。
 *
 * 用字典而不是字面量接口：宿主只负责"把这一页的值读出来、改一项、整份写回"，
 * 字段含义属于模块。范围的唯一权威在 Rust（`models/timer.rs`），
 * 前端**不夹取**——写回去什么，以返回值为准。
 */
export type ConfigValue = number | string | boolean
export type ConfigValues = Record<string, ConfigValue>

export const getTimerConfig = () => invoke<ConfigValues>('timer_get_config')

export const updateTimerConfig = (config: ConfigValues) =>
  invoke<ConfigValues>('timer_update_config', { config })
