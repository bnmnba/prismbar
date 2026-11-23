/**
 * 本地 id：时间戳 + 随机尾巴。
 *
 * 不用 `crypto.randomUUID()`——它要求 secure context，桌面壳里的自定义协议不保证满足；
 * 也不为两个模块各写一份（待办与计时都要生成 id）。
 */
export function newId(): string {
  return `${Date.now().toString(36)}-${Math.random().toString(36).slice(2, 8)}`
}
