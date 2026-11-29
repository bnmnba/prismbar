<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref } from 'vue'
import { listen } from '@tauri-apps/api/event'
import type { UnlistenFn } from '@tauri-apps/api/event'
import { getVersion } from '@tauri-apps/api/app'
import { getCurrentWindow } from '@tauri-apps/api/window'
import { MODULES, TAB_MODULES } from '../modules/host/demoModules'
import type {
  ModuleEntry,
  ModuleSettingsPage,
  SettingItem as ModuleSettingItem,
} from '../modules/host/demoModules'
import CalcPage from '../components/panel/CalcPage.vue'
import ClockPage from '../components/panel/ClockPage.vue'
import TodoPage from '../components/panel/TodoPage.vue'
import ToolsPage from '../components/panel/ToolsPage.vue'
import type { ConfigValues } from '../services/timerService'
import {
  phaseLabel,
  TIMER_STATE_CHANGED,
  TIMER_TICK,
  getTimerState,
  pauseTimer,
  resumeTimer,
  startTimer,
  stopTimer,
} from '../services/timerService'
import type { TimerView } from '../services/timerService'
import { formatDuration } from '../services/format'
import { closePanel } from '../services/panelService'
import {
  MODULE_REGISTRY_CHANGED,
  getModuleOrder,
  moveItem,
  normalizeOrder,
  reorderModules,
} from '../services/moduleService'
import {
  APP_LANGUAGE_CHANGED,
  exitApp,
  getAutostart,
  setAutostart,
  setLanguage,
} from '../services/systemService'
import type { AutostartState } from '../services/systemService'
import { LANG_NAMES, LANGS, locale, setLocale, t } from '../i18n'
import type { Lang } from '../i18n'
import { getShotHotkey, setShotHotkey } from '../services/toolService'
import type { HotkeyCombo, HotkeyState } from '../services/toolService'
import {
  applyScale,
  getMetrics,
  panelScale,
  setArea,
  setGuardWidth,
  setScale,
  setTickWidth,
} from '../services/uiService'
import type { UiMetrics } from '../services/uiService'

/**
 * 面板一次只显示一页。运行页与设置页是两个入口，靠 `kind` 分开：
 * 切换条进运行页（用），「我的」里的列表进设置页（配）。
 * 面板只有三种页：运行页、设置页、「我的」。没有模块管理动作（ADR-002 §2.4）。
 */
type Page =
  | { kind: 'run'; moduleId: string }
  | { kind: 'settings'; moduleId: string }
  | { kind: 'mine' }

const page = ref<Page>({ kind: 'run', moduleId: TAB_MODULES[0]?.id ?? '' })
const metrics = ref<UiMetrics>({
  scale: 1,
  tickWidth: 2,
  guardWidth: 2,
  guardWidthSet: false,
  area: 'monitor',
})
const autostart = ref<AutostartState>({ enabled: false, available: false })
const version = ref('—')
const busy = ref(false)
/** 截屏快捷键（应用设置页那一行）。挂载时读一次，改完用命令返回值回填。 */
const shotHotkey = ref<HotkeyState | null>(null)
/** 正在捕获新组合：下一个按键就是新组合，Esc 退出捕获且不改值。 */
const capturingHotkey = ref(false)
/** 捕获期间的一句提示：按下的组合不带修饰键时，告诉用户为什么没生效。 */
const hotkeyHint = ref<string | null>(null)
/** 计时状态：Rust 是唯一权威，这里只做最后一次快照（ADR-004 §7）。 */
const timer = ref<TimerView | null>(null)

/**
 * 模块顺序（ADR-002 §2.4）。初值就是声明序——「没存过顺序」与「按声明序」
 * 是同一个结果，所以读到空数组不必特殊对待。
 *
 * 它只决定两处：切换条与下面那个列表。**柱体不跟着重排**——柱的排列由 Rust 的
 * `bar::BAR_MODULES` 给出（ADR-018 §8），面板拖出来的顺序到不了那儿。
 */
const declaredIds = MODULES.map((module) => module.id)
/** 恒沉底的模块（`listLast`）钉死末位：不可拖、不可被越过。 */
const tailIds = MODULES.filter((module) => module.listLast === true).map((module) => module.id)
const moduleOrder = ref<string[]>(declaredIds)
/** 落盘失败时留在页面上的一句话。auto-clear 会让用户错过它，所以一直留到下次拖动。 */
const orderError = ref<string | null>(null)

/** 拖动中的一次手势。`null` = 没在拖。 */
interface DragState {
  id: string
  /** 起始下标（在 `orderedModules` 里） */
  from: number
  /** 指针起始的视口 Y，被拖动那行跟着它走 */
  y0: number
  dy: number
  /** 落点：插在第几项之前（0..可拖项数） */
  to: number
}
const drag = ref<DragState | null>(null)
const listEl = ref<HTMLElement | null>(null)
/** 拖动开始时量的行矩形（视口坐标）。拖动期间列表不重排，量一次就够。 */
let rowRects: Array<{ top: number; bottom: number }> = []

/** 按用户顺序排好的模块。存档里可能有多余或缺少的 id，这里一律归一化。 */
const orderedModules = computed<ModuleEntry[]>(() => {
  const byId = new Map(MODULES.map((module) => [module.id, module]))
  const result: ModuleEntry[] = []
  for (const id of normalizeOrder(moduleOrder.value, declaredIds, tailIds)) {
    const module = byId.get(id)
    if (module !== undefined) result.push(module)
  }
  return result
})

/** 切换条 = 声明了 `tab` 的模块，按用户顺序；「我的」在模板里固定末尾。 */
const tabModules = computed(() => orderedModules.value.filter((module) => module.tab))

/** 可拖的范围：钉死末位的那几条不参与，落点也不能越过它。 */
const sortableCount = computed(
  () => orderedModules.value.filter((module) => module.listLast !== true).length,
)

/** 落点画在哪一行上方。原地不动（`to === from` 或紧接其后）不画线。 */
const dropAt = computed(() => {
  const current = drag.value
  if (current === null) return null
  if (current.to === current.from || current.to === current.from + 1) return null
  return current.to
})

const unlisteners: UnlistenFn[] = []

const currentModule = computed(() => {
  const current = page.value
  if (current.kind === 'mine') return null
  return MODULES.find((module) => module.id === current.moduleId) ?? null
})
const isMine = computed(() => page.value.kind === 'mine')

/** 柱体细到接近 1 物理像素时给一句提示（ADR-011 §5）。 */
const tooThin = computed(() => metrics.value.scale < 0.8)

/** 10 vpx 在当前缩放与系统缩放下是多少物理像素——设置页要显示等效值（ADR-011 §4）。 */
const tenVpxPhysical = computed(() =>
  Math.round(10 * metrics.value.scale * (window.devicePixelRatio || 1)),
)

/** 阶段：专注 / 短休 / 长休。未开始与暂停不再加后缀——两者对用户是同一件事"没在跑"。 */
const phaseText = computed(() => {
  const state = timer.value
  if (state === null) return '—'
  return phaseLabel(state.phase)
})

const elapsedText = computed(() =>
  timer.value === null ? '—' : formatDuration(timer.value.elapsedSeconds),
)
const fillPercentText = computed(() =>
  timer.value === null ? '—' : `${(timer.value.fill * 100).toFixed(2)}%`,
)
const todayText = computed(() =>
  timer.value === null ? '—' : t('panel.facts.todayValue', { n: timer.value.todayRounds }),
)

/**
 * 计时操作。结果直接回填：Rust 返回的就是权威快照，前端不自己推算下一秒
 * （ADR-004 §7）。
 */
async function timerAction(action: 'start' | 'pause' | 'resume' | 'stop') {
  if (busy.value) return
  busy.value = true

  try {
    const run = {
      start: startTimer,
      pause: pauseTimer,
      resume: resumeTimer,
      stop: stopTimer,
    }[action]
    timer.value = await run()
  } catch (error) {
    console.error(`[prismbar] 计时操作失败（${action}）`, error)
  } finally {
    busy.value = false
  }
}

/**
 * 设置页的一行。把声明式 `SettingItem` 摊平成可渲染的形状，
 * 免得模板里对联合类型做窄化——模板不做类型体操。
 */
interface Row {
  label: string
  kind:
    | 'text'
    | 'readonly'
    | 'version'
    | 'autostart'
    | 'scale'
    | 'area'
    | 'width'
    | 'minutes'
    | 'count'
    | 'seconds'
    | 'toggle'
    | 'inline'
    | 'shot-hotkey'
    | 'lang'
  value: string | null
  note: string | null
  min: number
  max: number
  step: number
  widthKind: 'tick' | 'guard' | null
  /** 配置键。`minutes` / `count` 用这一个；`inline` 用下面的 `fields` */
  key: string | null
  template: string | null
  fields: string[]
}

/** 有 `noteKey` 的项，`null` 表示这一行没有注解。 */
function noteOf(item: { noteKey: string | null }): string | null {
  return item.noteKey === null ? null : t(item.noteKey)
}

function toRow(item: ModuleSettingItem): Row {
  const base: Row = {
    label: t(item.labelKey),
    kind: 'text',
    value: null,
    note: null,
    min: 0,
    max: 0,
    step: 0,
    widthKind: null,
    key: null,
    template: null,
    fields: [],
  }

  switch (item.kind) {
    case 'text':
      return { ...base, value: item.value }
    case 'readonly':
      return { ...base, kind: 'readonly', note: noteOf(item) }
    case 'version':
      return { ...base, kind: 'version' }
    case 'lang':
      return { ...base, kind: 'lang', note: noteOf(item) }
    case 'autostart':
      return { ...base, kind: 'autostart', note: noteOf(item) }
    case 'shot-hotkey':
      return { ...base, kind: 'shot-hotkey', note: noteOf(item) }
    case 'scale':
      return { ...base, kind: 'scale', min: item.min, max: item.max, step: item.step, note: noteOf(item) }
    case 'area':
      return { ...base, kind: 'area', note: noteOf(item) }
    case 'minutes':
      return { ...base, kind: 'minutes', key: item.key, note: noteOf(item) }
    case 'count':
      return { ...base, kind: 'count', key: item.key, note: noteOf(item) }
    case 'seconds':
      return { ...base, kind: 'seconds', key: item.key, note: noteOf(item) }
    case 'toggle':
      return { ...base, kind: 'toggle', key: item.key, note: noteOf(item) }
    case 'inline':
      return {
        ...base,
        kind: 'inline',
        template: t(item.templateKey),
        fields: item.fields,
        note: noteOf(item),
      }
    case 'tick-width':
      return {
        ...base,
        kind: 'width',
        widthKind: 'tick',
        min: item.min,
        max: item.max,
        note: noteOf(item),
      }
    case 'guard-width':
      return {
        ...base,
        kind: 'width',
        widthKind: 'guard',
        min: item.min,
        max: item.max,
        note: noteOf(item),
      }
  }
}

const rows = computed<Row[]>(() =>
  (currentModule.value?.settingsPage?.items ?? []).map(toRow),
)

/**
 * 当前设置页的模块配置。`null` = 这一页没有可改的配置（应用设置那页），
 * 或者还没读回来。宿主持有的就是这份字典，不认识里面任何一个字段。
 */
const configValues = ref<ConfigValues | null>(null)

/** 进设置页时读一次。每次都读——配置只有用户自己能改，缓存只会多一份可能过期的真相。 */
async function loadConfig(settingsPage: ModuleSettingsPage | null) {
  const config = settingsPage?.config ?? null
  if (config === null) {
    configValues.value = null
    return
  }

  try {
    configValues.value = await config.load()
  } catch (error) {
    console.error('[prismbar] 读取模块配置失败', error)
    configValues.value = null
  }
}

/** 输入框里显示的文本：时长按分钟，其余按原值。 */
function fieldText(row: Row, configKey: string): string {
  const value = configValues.value?.[configKey]
  if (typeof value !== 'number') return ''
  return String(row.kind === 'minutes' ? Math.round(value / 60) : value)
}

/**
 * 提交一个输入框。空值或非数字不写盘，把框还原成当前值——
 * 那不是"悄悄兜底"，是"这次输入无效，什么也不该发生"。
 *
 * 越界交给 Rust 夹取，返回值回填：输入 200 分钟，框里会变成 120。
 */
async function commitField(row: Row, configKey: string, event: Event) {
  const input = event.target as HTMLInputElement
  const config = currentModule.value?.settingsPage?.config ?? null
  const values = configValues.value
  if (config === null || values === null || configKey === '') return

  // 空串要先挡住：`Number('')` 是 0，否则清空输入框会被当成"时长 0"提交上去
  const raw = input.value.trim()
  const parsed = raw === '' ? Number.NaN : Number(raw)
  if (!Number.isFinite(parsed)) {
    input.value = fieldText(row, configKey)
    return
  }

  // 分钟在存储里是秒（ADR-004 §4）；个数与"第几分钟"原样传
  const stored = row.kind === 'minutes' ? parsed * 60 : parsed

  busy.value = true
  try {
    configValues.value = await config.save({ ...values, [configKey]: stored })
    input.value = fieldText(row, configKey)
  } catch (error) {
    console.error('[prismbar] 保存模块配置失败', error)
    input.value = fieldText(row, configKey)
  } finally {
    busy.value = false
  }
}

/** `toggle` 行当前的值。缺省按关：配置里没有这个键时，界面不该显示"已开启"。 */
function flagValue(row: Row): boolean {
  return configValues.value?.[row.key ?? ''] === true
}

/**
 * 开关一行：写回取反值，用 Rust 返回的整份配置回填（与输入框同一条通路）。
 * 不乐观更新：先落盘、再按返回值改界面，失败时界面仍停在真实值上。
 */
async function toggleFlag(row: Row) {
  if (busy.value) return
  const config = currentModule.value?.settingsPage?.config ?? null
  const values = configValues.value
  const key = row.key ?? ''
  if (config === null || values === null || key === '') return

  busy.value = true
  try {
    configValues.value = await config.save({ ...values, [key]: !flagValue(row) })
  } catch (error) {
    console.error('[prismbar] 保存模块配置失败', error)
  } finally {
    busy.value = false
  }
}

/** `inline` 行的一段：要么是一段文字，要么是第几个输入框。 */
interface TemplatePart {
  text: string | null
  index: number | null
}

/** 把「每 {0} 个番茄钟结束、进入休息时……」切成文字与占位。占位可以只有一个。 */
function templateParts(template: string): TemplatePart[] {
  const parts: TemplatePart[] = []
  const pattern = /\{(\d+)\}/g
  let cursor = 0
  let match: RegExpExecArray | null

  while ((match = pattern.exec(template)) !== null) {
    if (match.index > cursor) {
      parts.push({ text: template.slice(cursor, match.index), index: null })
    }
    parts.push({ text: null, index: Number(match[1]) })
    cursor = match.index + match[0].length
  }

  if (cursor < template.length) parts.push({ text: template.slice(cursor), index: null })
  return parts
}

function inlineKey(row: Row, part: TemplatePart): string {
  return row.fields[part.index ?? 0] ?? ''
}

/** 这一行当前的值。两个柱宽各取各的，互不联动（ADR-003 §2.4.2）。 */
function currentValue(widthKind: 'tick' | 'guard' | null): number {
  return Math.round(widthKind === 'guard' ? metrics.value.guardWidth : metrics.value.tickWidth)
}

/**
 * 进某个模块的运行页。切换条与柱体都走这里。
 *
 * 没有运行页的模块（应用设置）**不改当前页**：点它那条柱只负责"打开面板"，
 * 用户回来看到的是上次离开时那一页（ADR-002 §2.3 规则 2/3，2026-11-23 修订）。
 * 它的设置页从「我的」进——那里本来就是唯一的入口。
 */
function openRun(moduleId: string) {
  const module = MODULES.find((entry) => entry.id === moduleId)
  if (!module || module.runPage === null) return

  page.value = { kind: 'run', moduleId }
}

function openSettings(moduleId: string) {
  const module = MODULES.find((entry) => entry.id === moduleId)
  // 没有设置页的模块不可进（「我的」里那一行也没有 `›`）
  if (!module || module.settingsPage === null) return
  page.value = { kind: 'settings', moduleId }
  void loadConfig(module.settingsPage)
}

function openMine() {
  page.value = { kind: 'mine' }
  configValues.value = null
}

/** 恒沉底的模块钉死末位（ADR-002 §2.4 约束表）。 */
function isPinned(module: ModuleEntry): boolean {
  return module.listLast === true
}

/** 三道杠把手按下：开始一次拖动。 */
function startDrag(event: PointerEvent, index: number) {
  if (event.button !== 0 || busy.value) return
  const module = orderedModules.value[index]
  if (module === undefined || isPinned(module)) return

  // 不让浏览器把这次按下解释成"选中文字"或"开始滚动"
  event.preventDefault()
  measureRows()
  ;(event.currentTarget as HTMLElement).setPointerCapture(event.pointerId)
  drag.value = { id: module.id, from: index, y0: event.clientY, dy: 0, to: index }
}

/** 量一次每行的位置。拖动期间列表不重排，所以量一次就够。 */
function measureRows() {
  const rows = listEl.value?.children ?? []
  rowRects = Array.from(rows).map((row) => {
    const rect = row.getBoundingClientRect()
    return { top: rect.top, bottom: rect.bottom }
  })
}

/**
 * 光标落在第几个插入位。判据是「过了这一行的中线」而不是「指针在这行里」——
 * 后者在两行交界处会来回跳。
 */
function dropIndexAt(clientY: number): number {
  const limit = sortableCount.value
  let to = 0
  for (let index = 0; index < limit; index += 1) {
    const rect = rowRects[index]
    if (rect === undefined) break
    if (clientY > (rect.top + rect.bottom) / 2) to = index + 1
  }
  return to
}

function moveDrag(event: PointerEvent) {
  const current = drag.value
  if (current === null) return
  drag.value = { ...current, dy: event.clientY - current.y0, to: dropIndexAt(event.clientY) }
}

/** 被拖起来那一行跟着指针走，原来的位置留一个空档（界面不预告结果，落点靠那条线说）。 */
function rowStyle(module: ModuleEntry): Record<string, string> | undefined {
  const current = drag.value
  if (current === null || current.id !== module.id) return undefined
  return { transform: `translateY(${current.dy}px)` }
}

async function endDrag() {
  const current = drag.value
  drag.value = null
  if (current === null) return

  // 以"屏上这一份"为准算新顺序：`moduleOrder` 可能在归一化前后形状不同
  const before = orderedModules.value.map((module) => module.id)
  const next = moveItem(before, current.from, current.to)
  // 原地放下不发命令：一次没有意义的写盘，也是一次可能的失败提示
  if (sameOrder(before, next)) return
  await commitOrder(next)
}

function sameOrder(left: string[], right: string[]): boolean {
  return left.length === right.length && left.every((id, index) => id === right[index])
}

/** 写顺序。不做乐观更新：成功才换列表，失败时列表本来就没动过（ADR-006 §3.2）。 */
async function commitOrder(ids: string[]) {
  busy.value = true
  orderError.value = null
  try {
    moduleOrder.value = normalizeOrder(await reorderModules(ids), declaredIds, tailIds)
  } catch (error) {
    console.error('[prismbar] 保存模块顺序失败', error)
    orderError.value = t('panel.mine.orderFailed')
  } finally {
    busy.value = false
  }
}

/** 读一次存档里的顺序。读不到就是声明序——顺序不该挡住整个面板。 */
async function loadOrder() {
  try {
    moduleOrder.value = normalizeOrder(await getModuleOrder(), declaredIds, tailIds)
  } catch (error) {
    console.error('[prismbar] 读取模块顺序失败', error)
  }
}

/** 三个度量项共用一个步进器：命令不同，读回来的都是全量 metrics。 */
async function nudge(kind: 'scale' | 'tick' | 'guard', delta: number) {
  if (busy.value) return
  busy.value = true
  try {
    let next: UiMetrics
    if (kind === 'scale') {
      // 缩放步进 0.1，先落到步进网格上，免得浮点累加出 1.2000000000000002
      next = await setScale(Math.round((metrics.value.scale + delta) * 10) / 10)
    } else if (kind === 'tick') {
      next = await setTickWidth(metrics.value.tickWidth + delta)
    } else {
      next = await setGuardWidth(metrics.value.guardWidth + delta)
    }

    metrics.value = next
    // 面板不随缩放缩小（ADR-011 §2.7）：Rust 的 panel_factor 用的是同一个口径
    applyScale(panelScale(next.scale))
  } catch (error) {
    console.error('[prismbar] 修改界面度量失败', error)
  } finally {
    busy.value = false
  }
}

/**
 * 换界面语言（ADR-020 §4）。落盘由 Rust 做，这里只把返回值交给 `setLocale`，
 * 随后所有挂着的窗口都会收到 `app:language-changed` 自己重画。
 *
 * 不做乐观更新：写盘失败时界面停在原来的语言上，不会出现"看起来换了、重启又变回去"。
 */
async function chooseLanguage(next: Lang) {
  if (busy.value || locale.value === next) return
  busy.value = true
  try {
    setLocale(await setLanguage(next))
  } catch (error) {
    console.error('[prismbar] 切换界面语言失败', error)
  } finally {
    busy.value = false
  }
}

/** 切柱体所贴的边界。两个具名选项，点哪个就存哪个，不靠取反猜。 */
async function chooseArea(area: UiMetrics['area']) {
  if (busy.value || metrics.value.area === area) return
  busy.value = true
  try {
    metrics.value = await setArea(area)
  } catch (error) {
    console.error('[prismbar] 修改柱体区域失败', error)
  } finally {
    busy.value = false
  }
}

/** 两个柱宽共用一条通路：`tick` 改刻度，`guard` 改兜底柱。 */
async function nudgeWidth(widthKind: 'tick' | 'guard' | null, delta: number) {
  if (widthKind === null) return
  await nudge(widthKind, delta)
}

async function toggleAutostart() {
  if (busy.value || !autostart.value.available) return
  busy.value = true
  try {
    autostart.value = await setAutostart(!autostart.value.enabled)
  } catch (error) {
    console.error('[prismbar] 修改开机启动失败', error)
  } finally {
    busy.value = false
  }
}

async function quit() {
  try {
    await exitApp()
  } catch (error) {
    console.error('[prismbar] 退出失败', error)
  }
}

/**
 * 标题栏拖动。**必须避开标题栏里的按钮**。
 *
 * `startDragging()` 在 Windows 上内部是 `SendMessageW(WM_NCLBUTTONDOWN, HTCAPTION)`——
 * 同步阻塞 WebView2 的 UI 线程去跑系统窗口移动循环。若在关闭按钮上冒泡触发它，
 * 循环结束时 `mouseup` 已经不在 Chromium 手里，`click` 要求「按下与抬起同一元素」，
 * 于是关闭按钮点了没反应（而且按住 × 拖还会把窗口拖走）。
 * 判断放在这里而不是给按钮加 `.stop`：将来标题栏再添按钮，不必每个人记得加。
 */
function dragPanel(event: PointerEvent) {
  if (event.button !== 0) return
  if ((event.target as HTMLElement | null)?.closest('button')) return
  void getCurrentWindow().startDragging()
}

/** 收起面板：× 按钮与 Esc 共用。失败要能在控制台看见，否则「点了没反应」无从查起。 */
async function close() {
  try {
    await closePanel()
  } catch (error) {
    console.error('[prismbar] 收起面板失败', error)
  }
}

// ---------------------------------------------------------------------------
// 截屏快捷键（应用设置页，ADR-015 §4）
// ---------------------------------------------------------------------------

/**
 * 读一次快捷键。**换语言之后要重读**：键名里带语言（`Ctrl+Num1` ↔ `Ctrl+数字键盘1`），
 * 那是 Rust 在命令出口按当时语言拼好的字符串，前端换字换不到它。
 */
async function refreshHotkey() {
  try {
    shotHotkey.value = await getShotHotkey()
  } catch (error) {
    console.error('[prismbar] 读取截屏快捷键失败', error)
  }
}

/** 组合当前是否被别的程序占着：有组合但没注册上。 */
const hotkeyOccupied = computed(
  () => shotHotkey.value !== null && shotHotkey.value.label !== null && !shotHotkey.value.registered,
)

function startHotkeyCapture() {
  capturingHotkey.value = true
  hotkeyHint.value = null
}

function cancelHotkeyCapture() {
  capturingHotkey.value = false
  hotkeyHint.value = null
}

/** 写回组合（或取消）。返回值是注册后的最终状态，直接回填——不乐观更新。 */
async function commitHotkey(combo: HotkeyCombo | null) {
  capturingHotkey.value = false
  hotkeyHint.value = null

  busy.value = true
  try {
    shotHotkey.value = await setShotHotkey(combo)
  } catch (error) {
    console.error('[prismbar] 设置截屏快捷键失败', error)
  } finally {
    busy.value = false
  }
}

/** 修饰键自己按下不算：组合必须有一个主键。 */
const MODIFIER_CODES = new Set([
  'ShiftLeft',
  'ShiftRight',
  'ControlLeft',
  'ControlRight',
  'AltLeft',
  'AltRight',
  'MetaLeft',
  'MetaRight',
])

/** 捕获期间的按键。`event.keyCode` 在 Windows 上就是 Win32 虚拟键码，直接上报。 */
function captureHotkeyKeydown(event: KeyboardEvent) {
  if (event.key === 'Escape') {
    event.preventDefault()
    cancelHotkeyCapture()
    return
  }

  if (MODIFIER_CODES.has(event.code)) return

  if (!(event.ctrlKey || event.altKey || event.metaKey)) {
    hotkeyHint.value = t('panel.hotkey.needModifier')
    return
  }

  event.preventDefault()
  void commitHotkey({
    ctrl: event.ctrlKey,
    alt: event.altKey,
    shift: event.shiftKey,
    win: event.metaKey,
    vk: event.keyCode,
  })
}

onMounted(async () => {
  try {
    const next = await getMetrics()
    metrics.value = next
    applyScale(panelScale(next.scale))
  } catch (error) {
    console.error('[prismbar] 读取界面度量失败', error)
  }

  try {
    autostart.value = await getAutostart()
  } catch (error) {
    console.error('[prismbar] 读取开机启动状态失败', error)
  }

  await refreshHotkey()

  try {
    version.value = await getVersion()
  } catch (error) {
    console.error('[prismbar] 读取版本号失败', error)
  }

  // 顺序只是展示偏好：读到就换、读不到就是声明序，不挡住别的事
  await loadOrder()
  unlisteners.push(
    await listen(MODULE_REGISTRY_CHANGED, () => {
      void loadOrder()
    }),
    await listen(APP_LANGUAGE_CHANGED, () => {
      void refreshHotkey()
    }),
  )

  // 事件只是通知：先主动取一次，之后靠 tick / state-changed 刷新（ADR-006 §4）
  try {
    timer.value = await getTimerState()
  } catch (error) {
    console.error('[prismbar] 读取计时状态失败', error)
  }

  unlisteners.push(
    await listen<TimerView>(TIMER_STATE_CHANGED, (event) => {
      timer.value = event.payload
    }),
    await listen<TimerView>(TIMER_TICK, (event) => {
      timer.value = event.payload
    }),
  )

  window.addEventListener('keydown', onKeydown)
})

onUnmounted(() => {
  for (const unlisten of unlisteners) unlisten()
  window.removeEventListener('keydown', onKeydown)
})

function onKeydown(event: KeyboardEvent) {
  // 捕获快捷键组合时按键全部归捕获逻辑：Esc 只退出捕获，不收起面板
  if (capturingHotkey.value) {
    captureHotkeyKeydown(event)
    return
  }
  if (event.key === 'Escape') void close()
}
</script>

<template>
  <div class="panel">
    <header class="title" @pointerdown="dragPanel">
      <span class="brand">{{ t('app.title') }}</span>
      <!-- 按下时不冒泡到 header：否则 startDragging 会吃掉这次点击（见 dragPanel 注释） -->
      <button
        class="close"
        type="button"
        :title="t('panel.close')"
        :aria-label="t('panel.closeAria')"
        @pointerdown.stop
        @click="close"
      >
        ×
      </button>
    </header>

    <nav class="tabs">
      <button
        v-for="module in tabModules"
        :key="module.id"
        class="tab"
        type="button"
        :class="{ 'is-active': page.kind !== 'mine' && page.moduleId === module.id }"
        @click="openRun(module.id)"
      >
        {{ t(module.nameKey) }}
      </button>
      <button
        class="tab is-mine"
        type="button"
        :class="{ 'is-active': isMine }"
        @click="openMine"
      >
        {{ t('panel.tab.mine') }}
      </button>
    </nav>

    <section class="body">
      <!-- 我的：模块管理 + 退出。管理动作只在这里，任何设置页里都没有 -->
      <template v-if="isMine">
        <h2 class="h2">{{ t('panel.mine.heading') }}</h2>
        <ul ref="listEl" class="list">
          <li
            v-for="(module, index) in orderedModules"
            :key="module.id"
            :class="{ 'is-drop-above': dropAt === index }"
          >
            <!-- 一行拆成两块：左边只负责拖，右边整块进设置页。
                 合成一个按钮的话，拖拽与点击会抢同一个 pointerdown，只能靠位移阈值猜 -->
            <div
              class="row"
              :class="{ 'is-dragging': drag !== null && drag.id === module.id }"
              :style="rowStyle(module)"
            >
              <button
                class="grip"
                type="button"
                :disabled="isPinned(module)"
                :aria-label="t('panel.mine.gripAria', { name: t(module.nameKey) })"
                :title="isPinned(module) ? t('panel.mine.gripPinned') : t('panel.mine.grip')"
                @pointerdown="startDrag($event, index)"
                @pointermove="moveDrag"
                @pointerup="endDrag"
                @pointercancel="endDrag"
              >
                <span aria-hidden="true" />
                <span aria-hidden="true" />
                <span aria-hidden="true" />
              </button>
              <button
                class="row-main"
                type="button"
                :disabled="module.settingsPage === null"
                @click="openSettings(module.id)"
              >
                <span class="row-name">{{ t(module.nameKey) }}</span>
                <span class="row-meta">{{ t('panel.mine.builtin') }}</span>
                <!-- 有设置页才有 ›：它表示这一行能进去，不是"这是个设置" -->
                <span v-if="module.settingsPage" class="chev" aria-hidden="true">›</span>
              </button>
            </div>
          </li>
        </ul>
        <p v-if="orderError !== null" class="note is-warn">{{ orderError }}</p>
        <p class="note">{{ t('panel.mine.reorderNote') }}</p>
        <p class="note">{{ t('panel.mine.chevNote') }}</p>

        <button class="quit" type="button" @click="quit">{{ t('panel.mine.quit') }}</button>
      </template>

      <!-- 模块不存在（刚被删掉、或柱上报了旧 id）：照样给一句，不留空面板 -->
      <p v-else-if="currentModule === null" class="empty">{{ t('panel.empty') }}</p>

      <!-- 设置页：该模块自己的配置 -->
      <template v-else-if="page.kind === 'settings'">
        <button class="back" type="button" @click="openMine">{{ t('panel.back') }}</button>
        <h2 class="h2">{{ t(currentModule.nameKey) }}</h2>

        <template v-if="currentModule.settingsPage">
          <div v-for="row in rows" :key="row.label" class="setting">
            <span class="setting-label">{{ row.label }}</span>

            <!-- 只读：一句事实，没有可操作的东西 -->
            <template v-if="row.kind === 'readonly'">
              <span class="setting-note">{{ row.note }}</span>
            </template>

            <template v-else-if="row.kind === 'text'">
              <span class="setting-value">{{ row.value }}</span>
            </template>

            <template v-else-if="row.kind === 'version'">
              <span class="setting-value">{{ version }}</span>
            </template>

            <template v-else-if="row.kind === 'autostart'">
              <button
                class="switch"
                type="button"
                :class="{ 'is-on': autostart.enabled }"
                :disabled="busy || !autostart.available"
                @click="toggleAutostart"
              >
                {{ autostart.enabled ? t('common.switch.on') : t('common.switch.off') }}
              </button>
              <span class="setting-note">
                {{ autostart.available ? row.note : `${row.note}${t('panel.autostart.devOnly')}` }}
              </span>
            </template>

            <!-- 截屏快捷键：点「更改」后下一个按键就是新组合；「不使用」是明确取消 -->
            <template v-else-if="row.kind === 'shot-hotkey'">
              <span v-if="capturingHotkey" class="setting-value">{{ t('panel.hotkey.capturing') }}</span>
              <span v-else class="setting-value">
                {{ shotHotkey?.label ?? t('panel.hotkey.unset') }}
              </span>
              <span v-if="capturingHotkey" class="segment">
                <button type="button" :disabled="busy" @click="cancelHotkeyCapture">
                  {{ t('panel.hotkey.cancel') }}
                </button>
              </span>
              <span v-else class="segment">
                <button type="button" :disabled="busy" @click="startHotkeyCapture">
                  {{ t('panel.hotkey.change') }}
                </button>
                <button
                  type="button"
                  :disabled="busy || shotHotkey?.label === null"
                  @click="commitHotkey(null)"
                >
                  {{ t('panel.hotkey.disable') }}
                </button>
              </span>
              <span v-if="hotkeyHint" class="setting-note is-warn">{{ hotkeyHint }}</span>
              <span v-else-if="hotkeyOccupied" class="setting-note is-warn">
                {{ t('panel.hotkey.occupied') }}
              </span>
              <span class="setting-note">{{ row.note }}</span>
            </template>

            <!-- 虚拟像素：带一把 10 vpx 的尺子，等效值直接写出来 -->
            <template v-else-if="row.kind === 'scale'">
              <span class="stepper">
                <button
                  type="button"
                  :disabled="busy || metrics.scale <= row.min + 0.001"
                  @click="nudge('scale', -row.step)"
                >
                  −
                </button>
                <span class="stepper-value">{{ metrics.scale.toFixed(1) }}</span>
                <button
                  type="button"
                  :disabled="busy || metrics.scale >= row.max - 0.001"
                  @click="nudge('scale', row.step)"
                >
                  +
                </button>
              </span>
              <div class="ruler">
                <span class="ruler-block" aria-hidden="true" />
                <span class="ruler-text">{{ t('panel.scale.ruler', { px: tenVpxPhysical }) }}</span>
                <span class="ruler-bar" aria-hidden="true" />
              </div>
              <span class="setting-note">{{ row.note }}</span>
              <span v-if="tooThin" class="setting-note is-warn">
                {{ t('panel.scale.tooThin') }}
              </span>
            </template>

            <!-- 柱体区域：两个具名选项，切的时候柱体与面板一起重摆 -->
            <template v-else-if="row.kind === 'area'">
              <span class="segment">
                <button
                  type="button"
                  :class="{ 'is-on': metrics.area === 'monitor' }"
                  :disabled="busy"
                  @click="chooseArea('monitor')"
                >
                  {{ t('panel.area.monitor') }}
                </button>
                <button
                  type="button"
                  :class="{ 'is-on': metrics.area === 'work' }"
                  :disabled="busy"
                  @click="chooseArea('work')"
                >
                  {{ t('panel.area.work') }}
                </button>
              </span>
              <span class="setting-note">{{ row.note }}</span>
            </template>

            <!-- 界面语言：两个具名选项，名字各写各的语言，不翻译 -->
            <template v-else-if="row.kind === 'lang'">
              <span class="segment">
                <button
                  v-for="option in LANGS"
                  :key="option"
                  type="button"
                  :class="{ 'is-on': locale === option }"
                  :disabled="busy"
                  @click="chooseLanguage(option)"
                >
                  {{ LANG_NAMES[option] }}
                </button>
              </span>
              <span class="setting-note">{{ row.note }}</span>
            </template>

            <!-- 时长：直接键入。越界由 Rust 夹取，回填的是最终生效值 -->
            <template v-else-if="row.kind === 'minutes'">
              <span class="field-group">
                <input
                  class="field"
                  type="text"
                  inputmode="numeric"
                  :value="fieldText(row, row.key ?? '')"
                  :disabled="busy || configValues === null"
                  @change="commitField(row, row.key ?? '', $event)"
                />
                <span class="field-unit">{{ t('common.minute') }}</span>
              </span>
              <span v-if="row.note" class="setting-note">{{ row.note }}</span>
            </template>

            <template v-else-if="row.kind === 'count'">
              <span class="field-group">
                <input
                  class="field"
                  type="text"
                  inputmode="numeric"
                  :value="fieldText(row, row.key ?? '')"
                  :disabled="busy || configValues === null"
                  @change="commitField(row, row.key ?? '', $event)"
                />
                <span class="field-unit">{{ t('common.count') }}</span>
              </span>
              <span v-if="row.note" class="setting-note">{{ row.note }}</span>
            </template>

            <!-- 秒：不折算分钟。遮屏只有几十秒，用分钟编辑会变成 0 -->
            <template v-else-if="row.kind === 'seconds'">
              <span class="field-group">
                <input
                  class="field"
                  type="text"
                  inputmode="numeric"
                  :value="fieldText(row, row.key ?? '')"
                  :disabled="busy || configValues === null"
                  @change="commitField(row, row.key ?? '', $event)"
                />
                <span class="field-unit">{{ t('common.second') }}</span>
              </span>
              <span v-if="row.note" class="setting-note">{{ row.note }}</span>
            </template>

            <!-- 布尔开关：与开机启动同一个外观，只是值来自模块配置 -->
            <template v-else-if="row.kind === 'toggle'">
              <button
                class="switch"
                type="button"
                :class="{ 'is-on': flagValue(row) }"
                :disabled="busy || configValues === null"
                @click="toggleFlag(row)"
              >
                {{ flagValue(row) ? t('common.switch.on') : t('common.switch.off') }}
              </button>
              <span v-if="row.note" class="setting-note">{{ row.note }}</span>
            </template>

            <!-- 一句话里嵌数字：句子的字不动，只有框里的数可改。
                 这样文案与调度不会脱钩——不是让用户自由写一句"每 20 分钟" -->
            <template v-else-if="row.kind === 'inline'">
              <p class="sentence">
                <template v-for="(part, index) in templateParts(row.template ?? '')" :key="index">
                  <span v-if="part.text !== null">{{ part.text }}</span>
                  <input
                    v-else
                    class="field is-inline"
                    type="text"
                    inputmode="numeric"
                    :value="fieldText(row, inlineKey(row, part))"
                    :disabled="busy || configValues === null"
                    @change="commitField(row, inlineKey(row, part), $event)"
                  />
                </template>
              </p>
              <span v-if="row.note" class="setting-note">{{ row.note }}</span>
            </template>

            <!-- 两个柱宽：各管一处，互不联动 -->
            <template v-else-if="row.kind === 'width'">
              <span class="stepper">
                <button
                  type="button"
                  :disabled="busy || currentValue(row.widthKind) <= row.min"
                  @click="nudgeWidth(row.widthKind, -1)"
                >
                  −
                </button>
                <span class="stepper-value">{{ currentValue(row.widthKind) }} vpx</span>
                <button
                  type="button"
                  :disabled="busy || currentValue(row.widthKind) >= row.max"
                  @click="nudgeWidth(row.widthKind, 1)"
                >
                  +
                </button>
              </span>
              <span v-if="row.widthKind === 'guard' && !metrics.guardWidthSet" class="setting-value">
                {{ t('panel.width.default') }}
              </span>
              <span class="setting-note">{{ row.note }}</span>
            </template>
          </div>
          <p v-if="currentModule.settingsPage.noteKey" class="note">
            {{ t(currentModule.settingsPage.noteKey) }}
          </p>
        </template>
        <p v-else class="empty">{{ t('panel.empty') }}</p>
      </template>

      <!-- 运行页：点柱体或切换条进来的那一页 -->
      <template v-else>
        <h2 class="h2">{{ t(currentModule.nameKey) }}</h2>
        <p class="hint">{{ t(currentModule.summaryKey) }}</p>

        <template v-if="currentModule.runPage">
          <!-- 番茄钟：宿主内渲染（`runPage.kind: 'timer'`），数据全部来自 Rust -->
          <template v-if="currentModule.runPage.kind === 'timer'">
            <dl class="facts">
              <div class="fact">
                <dt>{{ t('panel.facts.phase') }}</dt>
                <dd>{{ phaseText }}</dd>
              </div>
              <div class="fact">
                <dt>{{ t('panel.facts.elapsed') }}</dt>
                <dd>{{ elapsedText }}（{{ fillPercentText }}）</dd>
              </div>
              <div class="fact">
                <dt>{{ t('panel.facts.today') }}</dt>
                <dd>{{ todayText }}</dd>
              </div>
            </dl>

            <div class="actions">
              <!-- 未开始与暂停共用一个「开始」：对用户是同一件事"没在跑，按一下接着走"，
                   命令按状态分派；不区分状态是这一轮的明确决定 -->
              <button
                v-if="timer === null || timer.status !== 'running'"
                type="button"
                :disabled="busy || timer === null"
                @click="timerAction(timer?.status === 'paused' ? 'resume' : 'start')"
              >
                {{ t('panel.timer.start') }}
              </button>
              <template v-else>
                <button type="button" :disabled="busy" @click="timerAction('pause')">
                  {{ t('panel.timer.pause') }}
                </button>
                <button class="ghost" type="button" :disabled="busy" @click="timerAction('stop')">
                  {{ t('panel.timer.stop') }}
                </button>
              </template>
            </div>
          </template>

          <!-- 待办 / 计时 / 计算器 / 工具箱各自成页：宿主只认 kind，不认模块 id（ADR-002 §2.2） -->
          <TodoPage v-else-if="currentModule.runPage.kind === 'todo'" />
          <ClockPage v-else-if="currentModule.runPage.kind === 'clock'" />
          <CalcPage v-else-if="currentModule.runPage.kind === 'calc'" />
          <ToolsPage v-else-if="currentModule.runPage.kind === 'tools'" />
        </template>
        <p v-else class="empty">{{ t('panel.empty') }}</p>
      </template>
    </section>
  </div>
</template>

<style scoped>
.panel {
  display: flex;
  flex-direction: column;
  /*
   * 定高用视口单位，不用百分比：`height: 100%` 在这条链上实测落空（`html`/`body`/`#app`
   * 都写了 `height: 100%`，面板却按内容高度收缩），短页的下半截就成了透明窗口，
   * 桌面壁纸直接透出来。窗口本身就是视口，`100vh` 是要的那个数，且不依赖父级。
   *
   * 必须是定高而非 `min-height`：`.body` 里的运行页靠 `height: 100%` 撑开，
   * 而百分比要先有"确定的父高"才算得出来——只给下限时它退化成 auto，按钮就悬在中段。
   * `border-box` 把那 1px 边框算进来，否则整块会高出视口 2px。
   */
  box-sizing: border-box;
  height: 100vh;
  overflow: hidden;
  background: var(--panel-bg);
  color: var(--panel-fg);
  border: 1px solid var(--panel-line);
  /* 正文档：控件与正文同源，一页只有四档字号（tokens.css 的 --font-*） */
  font-size: var(--font-body);
  line-height: 1.5;
}

.title {
  display: flex;
  align-items: center;
  justify-content: space-between;
  flex: 0 0 auto;
  padding: calc(6 * var(--vpx)) calc(8 * var(--vpx));
  border-bottom: 1px solid var(--panel-line);
  /* 无边框窗口靠这里拖动（面板可激活，startDragging 在它身上有效） */
  cursor: move;
}

.brand {
  letter-spacing: calc(1 * var(--vpx));
  color: var(--panel-fg-dim);
}

.close {
  width: calc(18 * var(--vpx));
  height: calc(18 * var(--vpx));
  padding: 0;
  border: 0;
  background: transparent;
  color: var(--panel-fg-dim);
  font-size: calc(14 * var(--vpx));
  line-height: 1;
  cursor: pointer;
}

.close:hover {
  background: var(--panel-hover);
  color: var(--panel-fg);
}

.tabs {
  display: flex;
  flex: 0 0 auto;
  border-bottom: 1px solid var(--panel-line);
  overflow-x: auto;
}

.tab {
  flex: 0 0 auto;
  padding: calc(6 * var(--vpx)) calc(10 * var(--vpx));
  border: 0;
  border-bottom: calc(2 * var(--vpx)) solid transparent;
  background: transparent;
  color: var(--panel-fg-dim);
  font-size: var(--font-body);
  cursor: pointer;
}

.tab:hover {
  background: var(--panel-hover);
  color: var(--panel-fg);
}

.tab.is-active {
  color: var(--panel-fg);
  border-bottom-color: var(--phase-focus);
}

/* 「我的」恒在最后一位（ADR-002 §2.3） */
.tab.is-mine {
  margin-left: auto;
}

.body {
  flex: 1 1 auto;
  padding: calc(10 * var(--vpx)) calc(12 * var(--vpx)) calc(16 * var(--vpx));
  overflow-y: auto;
}

/*
 * 两处可滚动的容器（切换条横向、内容区纵向）共用一条细线：
 * 槽 10 vpx、线 2 vpx、四周留白 4 vpx，轨道与箭头都不画。
 * 线本身靠 content-box 裁出来，全程直角——这里不出现 border-radius（ADR-010 §4.1）。
 */
.tabs::-webkit-scrollbar,
.body::-webkit-scrollbar {
  width: var(--scrollbar-gutter);
  height: var(--scrollbar-gutter);
}

.tabs::-webkit-scrollbar-track,
.body::-webkit-scrollbar-track,
.tabs::-webkit-scrollbar-corner,
.body::-webkit-scrollbar-corner {
  background: transparent;
}

/* Windows 上 Chromium 默认给滚动条两端画箭头按钮，细线样式里必须关掉 */
.tabs::-webkit-scrollbar-button,
.body::-webkit-scrollbar-button {
  display: none;
  width: 0;
  height: 0;
}

/* 透明边框只做留白，命中区仍是整条 10 vpx 的槽，拖起来不费劲 */
.tabs::-webkit-scrollbar-thumb,
.body::-webkit-scrollbar-thumb {
  border: var(--scrollbar-inset) solid transparent;
  background-color: var(--scrollbar-thumb);
  background-clip: content-box;
}

.tabs::-webkit-scrollbar-thumb:hover,
.body::-webkit-scrollbar-thumb:hover {
  background-color: var(--scrollbar-thumb-hover);
}

.h2 {
  margin: calc(14 * var(--vpx)) 0 calc(6 * var(--vpx));
  font-size: var(--font-title);
  font-weight: 600;
  color: var(--panel-fg);
}

.h2:first-child {
  margin-top: 0;
}

.hint {
  margin: 0 0 calc(10 * var(--vpx));
  color: var(--panel-fg-dim);
  /* 整段说明：最小一档，行高放开（和正文同大时，一页里到处是同样大小的句子） */
  font-size: var(--font-meta);
  line-height: 1.55;
}

/* 运行页的事实列表：一行一项。字段名固定窄列、值左对齐——
   "自 2026年11月22日 19:40:12" 这种长值在面板宽度里必须能一眼读完 */
.facts {
  display: flex;
  flex-direction: column;
  gap: calc(4 * var(--vpx));
  margin: 0;
}

.fact {
  display: flex;
  align-items: baseline;
  gap: calc(8 * var(--vpx));
  padding: calc(6 * var(--vpx)) calc(8 * var(--vpx));
  border: 1px solid var(--panel-line);
}

.fact dt {
  flex: 0 0 calc(34 * var(--vpx));
  color: var(--panel-fg-dim);
  font-size: var(--font-meta);
}

.fact dd {
  margin: 0;
  font-variant-numeric: tabular-nums;
}

/*
 * 运行页底部操作：一到两个按钮，「结束」用幽灵样式降权。
 *
 * 主按钮不再实心反白：那会让它在暗色直角、全靠 1px 细线的页面里独占一块亮面，
 * 比其它控件都大一圈。现在主次只差在描边与文字色——尺寸全部来自 `--btn-*`（tokens.css）。
 */
/*
 * 动作贴着数据行，不压到底边：面板高度固定，几种页的内容长短不一，
 * "贴底"只在番茄钟这一页成立，换页就变成另一个位置——不如让它们跟着内容走。
 */
.actions {
  display: flex;
  justify-content: flex-end;
  gap: calc(6 * var(--vpx));
  margin-top: calc(12 * var(--vpx));
}

.actions button {
  height: var(--btn-h);
  padding: 0 calc(12 * var(--vpx));
  border: 1px solid var(--panel-fg);
  background: transparent;
  color: var(--panel-fg);
  font: inherit;
  font-size: var(--btn-font);
  cursor: pointer;
}

.actions button:hover:not(:disabled) {
  background: var(--panel-hover);
}

.actions button:disabled {
  opacity: 0.4;
  cursor: default;
}

.actions button.ghost {
  border-color: var(--panel-line);
  color: var(--panel-fg-dim);
}

.list {
  margin: 0;
  padding: 0;
  list-style: none;
}

/* 行的定位上下文：落点那条线要贴在行的上沿（`top: -1px` 正好压在分隔线上） */
.list > li {
  position: relative;
}

/* 整行是一个框：左把手 + 右主区，两块的 hover 一起亮，看起来仍是一行 */
.row {
  display: flex;
  align-items: center;
  gap: calc(6 * var(--vpx));
  width: 100%;
  padding: calc(6 * var(--vpx)) calc(8 * var(--vpx));
  border: 1px solid var(--panel-line);
  border-bottom: 0;
  background: transparent;
  color: inherit;
  font: inherit;
  text-align: left;
}

.list > li:last-child .row {
  border-bottom: 1px solid var(--panel-line);
}

.row:hover {
  background: var(--panel-hover);
}

/* 被拖起来的那一行：盖住它经过的行，不画阴影——这套界面只有 1px 细线，没有浮层 */
.row.is-dragging {
  position: relative;
  z-index: 2;
  background: var(--panel-bg);
  cursor: grabbing;
}

/*
 * 三道杠把手。用三根 1px 横线画，不用字符 ☰：字宽字重随字体变，1.3 缩放下会糊成一团。
 * `touch-action: none` 把指针交给我们自己——否则 WebView 会把它当成滚动手势。
 */
.grip {
  display: flex;
  flex-direction: column;
  justify-content: center;
  gap: calc(2 * var(--vpx));
  flex: 0 0 auto;
  width: calc(12 * var(--vpx));
  height: var(--btn-h);
  padding: 0;
  border: 0;
  background: transparent;
  color: var(--panel-fg-dim);
  cursor: grab;
  touch-action: none;
}

.grip > span {
  display: block;
  height: 1px;
  background: currentColor;
}

.grip:hover:not(:disabled) {
  color: var(--panel-fg);
}

/* 钉死末位的那条：把手只作提示，拖不动 */
.grip:disabled {
  cursor: default;
  opacity: 0.35;
}

/* 主区：点哪都能进设置页，不必去瞄一个小图标 */
.row-main {
  display: flex;
  align-items: center;
  gap: calc(8 * var(--vpx));
  flex: 1 1 auto;
  min-width: 0;
  padding: 0;
  border: 0;
  background: transparent;
  color: inherit;
  font: inherit;
  text-align: left;
  cursor: pointer;
}

.row-main:disabled {
  color: var(--panel-fg-dim);
  cursor: default;
}

/* 落点：一条与激活页签同色的线，画在"插到这一行之前"的位置 */
.list > li.is-drop-above::before {
  content: '';
  position: absolute;
  z-index: 3;
  top: -1px;
  right: 0;
  left: 0;
  height: 2px;
  background: var(--phase-focus);
}

.row-name {
  flex: 1 1 auto;
}

.row-meta {
  color: var(--panel-fg-dim);
  /* 行尾的注（"内置"）：注解档，跟名字拉开一档 */
  font-size: var(--font-meta);
  font-variant-numeric: tabular-nums;
}

.chev {
  color: var(--panel-fg-dim);
}

.back {
  margin: 0 0 calc(8 * var(--vpx));
  padding: 0;
  border: 0;
  background: transparent;
  color: var(--panel-fg-dim);
  font: inherit;
  cursor: pointer;
}

.back:hover {
  color: var(--panel-fg);
}

.setting {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: calc(8 * var(--vpx));
  padding: calc(6 * var(--vpx)) calc(8 * var(--vpx));
  border: 1px solid var(--panel-line);
  border-bottom: 0;
}

.setting:last-of-type {
  border-bottom: 1px solid var(--panel-line);
}

.setting-label {
  flex: 1 1 auto;
}

.setting-value {
  color: var(--panel-fg-dim);
  font-variant-numeric: tabular-nums;
}

.setting-note {
  flex: 1 1 100%;
  color: var(--panel-fg-dim);
  font-size: var(--font-meta);
  line-height: 1.55;
}

.setting-note.is-warn {
  color: var(--alert);
}

/* 可直接键入的数字框。不用 type=number：它的 spinner 与滚轮改值在这个尺寸里只会误触。
   高度与按钮同源，一行里的框、加减、开关才会落在同一条基线上。 */
.field-group {
  display: flex;
  align-items: center;
  gap: calc(4 * var(--vpx));
}

.field {
  box-sizing: border-box;
  width: calc(46 * var(--vpx));
  height: var(--btn-h);
  padding: 0 calc(4 * var(--vpx));
  border: 1px solid var(--panel-line);
  background: transparent;
  color: var(--panel-fg);
  font: inherit;
  font-size: var(--btn-font);
  font-variant-numeric: tabular-nums;
  text-align: right;
}

/* 嵌在句子里的框：窄一点，"20" 这种两位数要放得下，且与文字同一行 */
.field.is-inline {
  width: calc(30 * var(--vpx));
  margin: 0 calc(2 * var(--vpx));
  vertical-align: middle;
}

.field:focus {
  outline: none;
  border-color: var(--phase-focus);
}

.field:disabled {
  color: var(--panel-fg-dim);
  cursor: default;
  opacity: 0.5;
}

.field-unit {
  color: var(--panel-fg-dim);
  font-size: var(--font-meta);
}

/* 一行里的一句话：block 而不是 flex，文字才能自然折行（flex 会只在占位之间断） */
.sentence {
  flex: 1 1 100%;
  margin: 0;
  line-height: 2;
}

/* 10 vpx 的尺子：一块实心 + 一条柱体示意，都是 vpx，跟着缩放一起变 */
.ruler {
  display: flex;
  align-items: center;
  gap: calc(6 * var(--vpx));
  flex: 1 1 100%;
  padding: calc(4 * var(--vpx)) 0;
}

.ruler-block {
  width: calc(10 * var(--vpx));
  height: calc(10 * var(--vpx));
  background: var(--phase-focus);
}

.ruler-bar {
  width: calc(3 * var(--vpx));
  height: calc(22 * var(--vpx));
  background: var(--phase-idle);
}

.ruler-text {
  color: var(--panel-fg-dim);
  font-size: var(--font-meta);
  font-variant-numeric: tabular-nums;
}

.stepper {
  display: flex;
  align-items: center;
  gap: calc(6 * var(--vpx));
}

.stepper button {
  width: var(--btn-h);
  height: var(--btn-h);
  padding: 0;
  border: 1px solid var(--panel-line);
  background: transparent;
  color: var(--panel-fg);
  font-size: var(--btn-font);
  line-height: 1;
  cursor: pointer;
}

.stepper button:hover:not(:disabled) {
  background: var(--panel-hover);
}

.stepper button:disabled {
  color: var(--panel-fg-dim);
  cursor: default;
  opacity: 0.5;
}

.stepper-value {
  min-width: calc(46 * var(--vpx));
  text-align: right;
  font-variant-numeric: tabular-nums;
}

/* 两个具名模式：选中项用与开关一致的强调色，未选中的仍可点 */
.segment {
  display: flex;
  gap: calc(4 * var(--vpx));
}

.segment button {
  height: var(--btn-h);
  padding: 0 var(--btn-pad);
  border: 1px solid var(--panel-line);
  background: transparent;
  color: var(--panel-fg-dim);
  font: inherit;
  font-size: var(--btn-font);
  cursor: pointer;
}

.segment button.is-on {
  color: var(--panel-fg);
  border-color: var(--phase-short-break);
}

.segment button:disabled {
  cursor: default;
  opacity: 0.5;
}

.switch {
  height: var(--btn-h);
  padding: 0 var(--btn-pad);
  border: 1px solid var(--panel-line);
  background: transparent;
  color: var(--panel-fg-dim);
  font: inherit;
  font-size: var(--btn-font);
  cursor: pointer;
}

.switch.is-on {
  color: var(--panel-fg);
  border-color: var(--phase-short-break);
}

.switch:disabled {
  cursor: default;
  opacity: 0.5;
}

.note {
  margin: calc(8 * var(--vpx)) 0 0;
  color: var(--panel-fg-dim);
  font-size: var(--font-meta);
  line-height: 1.55;
}

.note.is-warn {
  color: var(--alert);
}

/* 模块没有这一页时留的一句话，不是错误状态 */
.empty {
  margin: calc(20 * var(--vpx)) 0 0;
  color: var(--panel-fg-dim);
  text-align: center;
}

.quit {
  box-sizing: border-box;
  width: 100%;
  height: var(--btn-h);
  margin-top: calc(18 * var(--vpx));
  padding: 0 var(--btn-pad);
  border: 1px solid var(--panel-line);
  background: transparent;
  color: var(--alert);
  font: inherit;
  font-size: var(--btn-font);
  cursor: pointer;
}

.quit:hover {
  background: var(--panel-hover);
}
</style>
