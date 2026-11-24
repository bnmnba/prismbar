<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref } from 'vue'
import { listen } from '@tauri-apps/api/event'
import type { UnlistenFn } from '@tauri-apps/api/event'
import { getVersion } from '@tauri-apps/api/app'
import { getCurrentWindow } from '@tauri-apps/api/window'
import { MODULES, TAB_MODULES } from '../modules/host/demoModules'
import type {
  ModuleSettingsPage,
  SettingItem as ModuleSettingItem,
} from '../modules/host/demoModules'
import CalcPage from '../components/panel/CalcPage.vue'
import ClockPage from '../components/panel/ClockPage.vue'
import TodoPage from '../components/panel/TodoPage.vue'
import type { ConfigValues } from '../services/timerService'
import {
  PHASE_LABEL,
  TIMER_STATE_CHANGED,
  TIMER_TICK,
  getTimerState,
  pauseTimer,
  resumeTimer,
  startTimer,
  stopTimer,
} from '../services/timerService'
import type { TimerView } from '../services/timerService'
import { formatDuration, formatMoment } from '../services/format'
import { closePanel, takePanelRequest } from '../services/panelService'
import { exitApp, getAutostart, setAutostart } from '../services/systemService'
import type { AutostartState } from '../services/systemService'
import {
  applyScale,
  getMetrics,
  panelScale,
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
const metrics = ref<UiMetrics>({ scale: 1, tickWidth: 2, guardWidth: 2, guardWidthSet: false })
const autostart = ref<AutostartState>({ enabled: false, available: false })
const version = ref('—')
const busy = ref(false)
/** 计时状态：Rust 是唯一权威，这里只做最后一次快照（ADR-004 §7）。 */
const timer = ref<TimerView | null>(null)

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

/** 阶段：专注 / 短休 / 长休；未开始与暂停各带一个后缀，避免看起来像在跑。 */
const phaseText = computed(() => {
  const state = timer.value
  if (state === null) return '—'
  const label = PHASE_LABEL[state.phase]
  if (state.status === 'idle') return `${label} · 未开始`
  if (state.status === 'paused') return `${label} · 已暂停`
  return label
})

const elapsedText = computed(() =>
  timer.value === null ? '—' : formatDuration(timer.value.elapsedSeconds),
)
const fillPercentText = computed(() =>
  timer.value === null ? '—' : `${(timer.value.fill * 100).toFixed(2)}%`,
)
const startedText = computed(() =>
  timer.value === null ? '—' : formatMoment(timer.value.startedAt),
)
const todayText = computed(() => (timer.value === null ? '—' : `${timer.value.todayRounds} 个`))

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
    | 'width'
    | 'minutes'
    | 'count'
    | 'seconds'
    | 'toggle'
    | 'inline'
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

function toRow(item: ModuleSettingItem): Row {
  const base: Row = {
    label: item.label,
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
      return { ...base, kind: 'readonly', note: item.note }
    case 'version':
      return { ...base, kind: 'version' }
    case 'autostart':
      return { ...base, kind: 'autostart', note: item.note }
    case 'scale':
      return { ...base, kind: 'scale', min: item.min, max: item.max, step: item.step, note: item.note }
    case 'minutes':
      return { ...base, kind: 'minutes', key: item.key, note: item.note }
    case 'count':
      return { ...base, kind: 'count', key: item.key, note: item.note }
    case 'seconds':
      return { ...base, kind: 'seconds', key: item.key, note: item.note }
    case 'toggle':
      return { ...base, kind: 'toggle', key: item.key, note: item.note }
    case 'inline':
      return {
        ...base,
        kind: 'inline',
        template: item.template,
        fields: item.fields,
        note: item.note,
      }
    case 'tick-width':
      return {
        ...base,
        kind: 'width',
        widthKind: 'tick',
        min: item.min,
        max: item.max,
        note: item.note,
      }
    case 'guard-width':
      return {
        ...base,
        kind: 'width',
        widthKind: 'guard',
        min: item.min,
        max: item.max,
        note: item.note,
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

  try {
    version.value = await getVersion()
  } catch (error) {
    console.error('[prismbar] 读取版本号失败', error)
  }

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

  // 首次创建面板时，那次点击的广播早于本窗口加载完成，所以还要主动取一次待办
  try {
    const requested = await takePanelRequest()
    if (requested !== null) openRun(requested)
  } catch (error) {
    console.error('[prismbar] 取待办模块失败', error)
  }

  unlisteners.push(
    await listen<string | null>('panel:module', (event) => {
      if (event.payload !== null) openRun(event.payload)
    }),
  )

  window.addEventListener('keydown', onKeydown)
})

onUnmounted(() => {
  for (const unlisten of unlisteners) unlisten()
  window.removeEventListener('keydown', onKeydown)
})

function onKeydown(event: KeyboardEvent) {
  if (event.key === 'Escape') void close()
}
</script>

<template>
  <div class="panel">
    <header class="title" @pointerdown="dragPanel">
      <span class="brand">彩虹柱</span>
      <!-- 按下时不冒泡到 header：否则 startDragging 会吃掉这次点击（见 dragPanel 注释） -->
      <button
        class="close"
        type="button"
        title="收起面板（Esc）"
        aria-label="收起面板"
        @pointerdown.stop
        @click="close"
      >
        ×
      </button>
    </header>

    <nav class="tabs">
      <button
        v-for="module in TAB_MODULES"
        :key="module.id"
        class="tab"
        type="button"
        :class="{ 'is-active': page.kind !== 'mine' && page.moduleId === module.id }"
        @click="openRun(module.id)"
      >
        {{ module.name }}
      </button>
      <button
        class="tab is-mine"
        type="button"
        :class="{ 'is-active': isMine }"
        @click="openMine"
      >
        我的
      </button>
    </nav>

    <section class="body">
      <!-- 我的：模块管理 + 退出。管理动作只在这里，任何设置页里都没有 -->
      <template v-if="isMine">
        <h2 class="h2">模块</h2>
        <ul class="list">
          <li v-for="module in MODULES" :key="module.id">
            <button
              class="row"
              type="button"
              :disabled="module.settingsPage === null"
              @click="openSettings(module.id)"
            >
              <span class="grip" aria-hidden="true">▮</span>
              <span class="row-name">{{ module.name }}</span>
              <span class="row-meta">内置</span>
              <!-- 有设置页才有 ›：它表示这一行能进去，不是"这是个设置" -->
              <span v-if="module.settingsPage" class="chev" aria-hidden="true">›</span>
            </button>
          </li>
        </ul>
        <p class="note">「›」表示这一行能进它的设置页；运行页在切换条上。</p>

        <button class="quit" type="button" @click="quit">退出彩虹柱</button>
      </template>

      <!-- 模块不存在（刚被删掉、或柱上报了旧 id）：照样给一句，不留空面板 -->
      <p v-else-if="currentModule === null" class="empty">暂无该页面</p>

      <!-- 设置页：该模块自己的配置 -->
      <template v-else-if="page.kind === 'settings'">
        <button class="back" type="button" @click="openMine">← 我的</button>
        <h2 class="h2">{{ currentModule.name }}</h2>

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
                {{ autostart.enabled ? '已开启' : '已关闭' }}
              </button>
              <span class="setting-note">
                {{ autostart.available ? row.note : `${row.note}（当前是开发构建，开关不可用）` }}
              </span>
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
                <span class="ruler-text">10 vpx ≈ {{ tenVpxPhysical }} 物理像素</span>
                <span class="ruler-bar" aria-hidden="true" />
              </div>
              <span class="setting-note">{{ row.note }}</span>
              <span v-if="tooThin" class="setting-note is-warn">
                缩放低于 0.8 时柱体会细到接近 1 物理像素，可能看不清。
              </span>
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
                <span class="field-unit">分钟</span>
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
                <span class="field-unit">个</span>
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
                <span class="field-unit">秒</span>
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
                {{ flagValue(row) ? '已开启' : '已关闭' }}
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
                默认
              </span>
              <span class="setting-note">{{ row.note }}</span>
            </template>
          </div>
          <p v-if="currentModule.settingsPage.note" class="note">
            {{ currentModule.settingsPage.note }}
          </p>
        </template>
        <p v-else class="empty">暂无该页面</p>
      </template>

      <!-- 运行页：点柱体或切换条进来的那一页 -->
      <template v-else>
        <h2 class="h2">{{ currentModule.name }}</h2>
        <p class="hint">{{ currentModule.summary }}</p>

        <template v-if="currentModule.runPage">
          <!-- 番茄钟：宿主内渲染（`runPage.kind: 'timer'`），数据全部来自 Rust -->
          <template v-if="currentModule.runPage.kind === 'timer'">
            <dl class="facts">
              <div class="fact">
                <dt>阶段</dt>
                <dd>{{ phaseText }}</dd>
              </div>
              <div class="fact">
                <dt>自</dt>
                <dd>{{ startedText }}</dd>
              </div>
              <div class="fact">
                <dt>已过</dt>
                <dd>{{ elapsedText }}（{{ fillPercentText }}）</dd>
              </div>
              <div class="fact">
                <dt>今日</dt>
                <dd>{{ todayText }}番茄钟</dd>
              </div>
            </dl>

            <div class="actions">
              <button
                v-if="timer === null || timer.status === 'idle'"
                type="button"
                :disabled="busy || timer === null"
                @click="timerAction('start')"
              >
                开始
              </button>
              <template v-else>
                <button
                  v-if="timer.status === 'running'"
                  type="button"
                  :disabled="busy"
                  @click="timerAction('pause')"
                >
                  暂停
                </button>
                <button v-else type="button" :disabled="busy" @click="timerAction('resume')">
                  继续
                </button>
                <button class="ghost" type="button" :disabled="busy" @click="timerAction('stop')">
                  结束
                </button>
              </template>
            </div>
          </template>

          <!-- 待办 / 计时 / 计算器各自成页：宿主只认 kind，不认模块 id（ADR-002 §2.2） -->
          <TodoPage v-else-if="currentModule.runPage.kind === 'todo'" />
          <ClockPage v-else-if="currentModule.runPage.kind === 'clock'" />
          <CalcPage v-else-if="currentModule.runPage.kind === 'calc'" />
        </template>
        <p v-else class="empty">暂无该页面</p>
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

/* 整行是一个按钮：点哪都能进设置页，不必去瞄一个小图标 */
.row {
  display: flex;
  align-items: center;
  gap: calc(8 * var(--vpx));
  width: 100%;
  padding: calc(6 * var(--vpx)) calc(8 * var(--vpx));
  border: 1px solid var(--panel-line);
  border-bottom: 0;
  background: transparent;
  color: inherit;
  font: inherit;
  text-align: left;
  cursor: pointer;
}

.list > li:last-child .row {
  border-bottom: 1px solid var(--panel-line);
}

.row:hover:not(:disabled) {
  background: var(--panel-hover);
}

/* 没有设置页的模块：整行不可点，只剩展示（拖动与删除随 M1.5 接） */
.row:disabled {
  color: var(--panel-fg-dim);
  cursor: default;
}

.grip {
  color: var(--panel-fg-dim);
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
