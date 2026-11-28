import { invoke } from '@tauri-apps/api/core'

/** 模块顺序变了（ADR-006 §4）。只用来让另一处重读，载荷是空的。 */
export const MODULE_REGISTRY_CHANGED = 'module:registry-changed'

/** 读用户拖出来的顺序。空数组 = 没存过，按声明序（ADR-002 §2.4）。 */
export const getModuleOrder = () => invoke<string[]>('module_get_order')

/**
 * 整份覆盖写，返回**归一化之后**的顺序。
 *
 * 不做乐观更新：拖动成功才改界面，失败时列表本来就没动过，
 * 「回滚」就是什么都不做（ADR-006 §3.2）。
 */
export const reorderModules = (ids: string[]) => invoke<string[]>('module_reorder', { ids })

/**
 * 把存档里的顺序对齐到当前的模块清单：丢掉不认识的 id、重复的只留第一个、
 * 缺的按声明序补在末尾，最后把 `tail` 里的 id 一律挪到末尾。
 *
 * 两边都要归一化：存档可能是上一个版本写的（模块删了、加了），
 * 而拖动只可能在完整清单上发生——所以这里是唯一的收口。
 *
 * `tail` 是钉死末位的那些（`bar.pin: 'last'` 的兜底柱）：它们在列表里不可拖、
 * 不可被越过，落盘的那份也不该把它们放在中间。
 */
export function normalizeOrder(order: string[], declared: string[], tail: string[] = []): string[] {
  const known = new Set(declared)
  const pinned = new Set(tail)
  const seen = new Set<string>()
  const result: string[] = []

  for (const id of order) {
    if (!known.has(id) || seen.has(id)) continue
    seen.add(id)
    result.push(id)
  }

  for (const id of declared) {
    if (seen.has(id)) continue
    result.push(id)
  }

  return [...result.filter((id) => !pinned.has(id)), ...result.filter((id) => pinned.has(id))]
}

/**
 * 把 `ids` 里第 `from` 项挪到第 `to` 个**插入位**（0..length）。
 *
 * `to` 是"插在谁前面"的位置而不是最终下标：拖到自己下面一位时 `to === from + 1`，
 * 那是原地不动。先删后插，`to > from` 时要减一，否则会多跨一格。
 */
export function moveItem(ids: string[], from: number, to: number): string[] {
  if (from < 0 || from >= ids.length) return ids

  const next = ids.slice()
  const [moved] = next.splice(from, 1)
  if (moved === undefined) return ids

  const target = to > from ? to - 1 : to
  next.splice(Math.max(0, Math.min(target, next.length)), 0, moved)
  return next
}
