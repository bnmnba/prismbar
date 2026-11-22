import { invoke } from '@tauri-apps/api/core'
import type { WindowAnchor } from '../types/anchor'

export const getAnchor = () => invoke<WindowAnchor>('window_get_anchor')

export const setAnchor = (next: WindowAnchor) => invoke<WindowAnchor>('window_set_anchor', { next })
