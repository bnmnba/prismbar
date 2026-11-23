/**
 * 待办的数据形状（ADR-013）。
 *
 * 待办**不占柱**：它没有"比例"可画，柱体只表达比例。整份数据存在 Rust，
 * 面板只做增删改排——跨重启还在的真相归 Rust，排序与文案归前端（AGENTS 铁律 19）。
 */
import { invoke } from '@tauri-apps/api/core'

export interface TodoItem {
  id: string
  text: string
}

export interface DoneItem {
  id: string
  text: string
  /** 完成时刻（UTC 秒）。历史按它倒序显示 */
  doneAt: number
}

export interface TodoBoard {
  /** 数组顺序 = 优先级，第 0 条最重要 */
  items: TodoItem[]
  /** 已完成的历史，可恢复 */
  done: DoneItem[]
}

export function emptyTodoBoard(): TodoBoard {
  return { items: [], done: [] }
}

export const getTodoBoard = () => invoke<TodoBoard>('todo_get')

/** 整份写回；返回归一化之后的那份（去空白、截断、拒空内容都由 Rust 做）。 */
export const saveTodoBoard = (board: TodoBoard) => invoke<TodoBoard>('todo_save', { board })
