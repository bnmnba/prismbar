import { invoke } from '@tauri-apps/api/core'

/**
 * 左键柱体：没开就开，已开就收起。**不切页面**——重开停在用户上次离开的那一页
 * （ADR-002 §2.3 规则 3，2026-11-28 修订）。返回面板现在是否可见，
 * 不要把「开/关」这份状态存两处。
 */
export const togglePanel = () => invoke<boolean>('panel_toggle')

export const closePanel = () => invoke<void>('panel_close')
