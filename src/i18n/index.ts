import { ref } from 'vue'
import { en } from './en'
import { zh } from './zh'

/**
 * 界面文案（ADR-020 §3.1）。
 *
 * 两种语言、一份扁平词典、一个 `t()`。不引 i18n 库：这里不需要复数、性别、日期规则
 * （日期由 `format.ts` 按语言给），只需要"查表 + 替换占位符"。
 *
 * `locale` 是 `ref`，`t()` 每次读它——所以组件在渲染里调 `t()` 就自动响应语言变化，
 * 不需要重新挂载窗口（ADR-020 §4）。
 */
export type Lang = 'zh' | 'en'

/** 设置页里那两个具名选项的顺序。语言名各自写自己的语言，不翻译。 */
export const LANGS: readonly Lang[] = ['zh', 'en']

/**
 * 语言的自称。**不进词典**：把「English」翻成「英语」正是这一位要避免的事——
 * 一个把界面切错语言的人，得能认出自己那一行。
 */
export const LANG_NAMES: Record<Lang, string> = { zh: '中文', en: 'English' }

const DICTIONARIES: Record<Lang, Record<string, string>> = { zh, en }

export const locale = ref<Lang>('zh')

/** 占位符：`{0}` / `{n}` / `{px}`。值里带 `$` 之类不会被当成替换模式（用函数替换）。 */
const PLACEHOLDER = /\{(\w+)\}/g

export type Vars = Record<string, string | number>

/**
 * 取一条文案。`vars` 里的键替换同名占位符，没有对应值的占位符原样留着——
 * 界面上看见一个 `{n}`，比看见一句漏了数字的话更容易定位。
 *
 * 缺键：回退到中文（英文词典漏一条时至少还能读），并打一条 error。不返回空串——
 * 空串在界面上等于"这里什么都没有"，比一句中文更难查。
 */
export function t(key: string, vars?: Vars): string {
  const text = DICTIONARIES[locale.value][key] ?? zh[key]
  if (text === undefined) {
    console.error(`[prismbar] 缺少文案：${key}`)
    return key
  }
  if (vars === undefined) return text

  return text.replace(PLACEHOLDER, (whole, name: string) =>
    Object.prototype.hasOwnProperty.call(vars, name) ? String(vars[name]) : whole,
  )
}

/**
 * 换语言：更新 `locale`（所有已挂载的页面立即重渲染），同时改文档语言与窗口标题。
 *
 * 只改状态，不写盘——落盘由 Rust 的 `app_set_language` 做（存档是唯一真相，ADR-007）。
 */
export function setLocale(next: Lang): void {
  locale.value = next
  document.documentElement.lang = next === 'zh' ? 'zh-CN' : 'en'
  // 无边框窗口看不到它，但任务管理器、Alt+Tab 与探针脚本按标题认窗口
  document.title = t('app.title')
}

/**
 * 开发期校验：两套词典的键集合必须一致。生产构建不做——
 * 这是一条构建期的规矩，不该让用户为它付启动时间。
 */
if (import.meta.env.DEV) {
  const zhKeys = new Set(Object.keys(zh))
  const enKeys = new Set(Object.keys(en))
  for (const key of zhKeys) {
    if (!enKeys.has(key)) console.error(`[prismbar] 英文词典缺少：${key}`)
  }
  for (const key of enKeys) {
    if (!zhKeys.has(key)) console.error(`[prismbar] 中文词典缺少：${key}`)
  }
}
