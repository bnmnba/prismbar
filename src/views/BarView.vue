<script setup lang="ts">
import { onMounted, onUnmounted, ref } from 'vue'
import { listen } from '@tauri-apps/api/event'
import type { UnlistenFn } from '@tauri-apps/api/event'
import BarRail from '../components/bar/BarRail.vue'
import { buildColumns, MODULES } from '../modules/host/demoModules'
import type { ClockBar } from '../modules/host/demoModules'
import { CLOCK_CHANGED, barStateOf, getClockBoard } from '../services/clockService'
import type { ClockBoard } from '../services/clockService'
import { togglePanel } from '../services/panelService'
import { appPing } from '../services/systemService'
import { getTimerState, pauseTimer, resumeTimer, startTimer } from '../services/timerService'
import {
  TIMER_PHASE_CHANGED,
  TIMER_STATE_CHANGED,
  TIMER_TICK,
} from '../services/timerService'
import type { TimerView } from '../services/timerService'
import { applyScale, getMetrics } from '../services/uiService'
import { getAnchor, setLayout } from '../services/windowService'
import type { UiMetrics } from '../services/uiService'
import type { BarEdge, WindowAnchor } from '../types/anchor'
import type { BarColumn } from '../types/bar'

/** Rust 判定完「这是一次点击」后回传的落点（窗口内物理像素）。 */
interface PointerPayload {
  button: 'left' | 'right'
  x: number
  y: number
}

const DEFAULT_METRICS: UiMetrics = { scale: 1, tickWidth: 2, guardWidth: 2, guardWidthSet: false }

/** 补问间隔：WebView2 有时先于命令层就绪，第一次失败不代表真断了。 */
const RETRY_MS = 1500

/**
 * 界面度量。读不到之前只有这份默认值——它够画，但**不够算窗口厚度**：
 * 厚度是 Rust 用 `uiScale × dpr` 换算的，CSS 这边乘的是 `--vpx`（同样来自 `uiScale`），
 * 两边必须是同一个 `uiScale`。所以 `metricsRead` 为 false 时 `syncLayout` 不上报。
 */
const metrics = ref<UiMetrics>(DEFAULT_METRICS)
const metricsRead = ref(false)
const columns = ref<BarColumn[]>(buildColumns(MODULES, DEFAULT_METRICS.guardWidth))
const offline = ref(false)
/** 柱体要画的运行时数据：进度、阶段、暂停。Rust 是唯一来源（ADR-004 §7）。 */
const timerState = ref<TimerView | null>(null)
/** 计时数据：只有"哪条上柱"和它的锚点/时长。读数由前端按此刻现算（ADR-013）。 */
const clockBoard = ref<ClockBoard>({ items: [], barId: null })
/** 计时那条柱的数据；`null` = 没有条目上柱，这条柱不存在（ADR-013 §3）。 */
const clockBar = ref<ClockBar | null>(null)

const edge = ref<BarEdge>('right')

const unlisteners: UnlistenFn[] = []
/** 待执行的补问。卸载时一并清掉，否则回调会落到已经拆掉的组件上。 */
const pendingTimers = new Set<number>()
/** 计时的填充随真实时间推进，1Hz 重算一次；番茄钟的推进由 Rust 的 tick 驱动。 */
let clockTimer: number | null = null

/** 到点再做一次。 */
function later(delayMs: number, action: () => void) {
  const id = window.setTimeout(() => {
    pendingTimers.delete(id)
    action()
  }, delayMs)
  pendingTimers.add(id)
}

function clockBarNow(): ClockBar | null {
  const state = barStateOf(clockBoard.value, Date.now())
  return state === null ? null : { ...state, revision: Math.floor(Date.now() / 1000) }
}

/**
 * 只重算渲染用的柱（不碰窗口厚度）。1Hz 刷新走这条，避免每秒重设一次窗口几何。
 */
function refreshColumns() {
  columns.value = buildColumns(
    MODULES,
    metrics.value.guardWidth,
    timerState.value,
    clockBar.value,
  )
}

/**
 * 读一次界面度量并落地。返回 `false` = 没读到，由调用方决定补问还是沿用默认值。
 *
 * 不在这里上报布局：挂载时计时数据还没读到，早报一次只会让窗口白变一次厚度。
 */
async function readMetrics(): Promise<boolean> {
  try {
    const next = await getMetrics()
    metrics.value = next
    metricsRead.value = true
    applyScale(next.scale)
    return true
  } catch (error) {
    console.error('[prismbar] 读取界面度量失败', error)
    return false
  }
}

/**
 * 重读度量并补一次布局：补问、以及换了边之后都要走这条。
 *
 * 兜底柱宽度是**按「屏幕 × 边」各存一份**的（ADR-011 §2.3），换边不重读就会拿着上一条边的
 * 宽度画下去；读不到就照现有柱宽继续画，只在日志里报错。
 */
async function reloadMetrics() {
  if (await readMetrics()) {
    await syncLayout()
    return
  }
  console.error('[prismbar] 界面度量仍不可用，柱宽沿用当前值')
}

/**
 * 计时数据变了：**柱数可能变**（上柱 / 取消上柱），所以不能只刷新颜色，
 * 有变化时必须重报布局让 Rust 重设窗口厚度（ADR-003 §2.4）。
 */
function applyClock(board: ClockBoard) {
  const had = clockBar.value !== null
  clockBoard.value = board
  clockBar.value = clockBarNow()
  const has = clockBar.value !== null

  if (had !== has) {
    void syncLayout()
    return
  }
  refreshColumns()
}

/**
 * 重建柱布局并上报。顺序 = 模块在面板里的顺序，兜底柱恒在最后。
 * 窗口厚度是 `Σ 柱宽`（无缝隙），由 Rust 派生后重设窗口；返回值是夹过的宽度，
 * 以它为准——柱宽越界时状态跟着宿主走，不留第二份真相。
 *
 * **度量没读到就不上报**：默认柱宽是"能画"的值，不是"能算厚度"的值。拿它上报会让
 * 窗口厚度按 `默认 uiScale` 算、而页面按自己的 `--vpx` 画，两边差出几个像素，
 * 余量就落在屏幕边缘那一侧（ADR-011 §2.2）。
 */
async function syncLayout() {
  refreshColumns()
  const next = columns.value

  if (!metricsRead.value) {
    console.error('[prismbar] 界面度量未知，本轮不上报柱布局')
    return
  }

  try {
    const applied = await setLayout(next.map((column) => column.width))
    columns.value = next.map((column, index) => ({
      ...column,
      width: applied.widths[index] ?? column.width,
    }))
  } catch (error) {
    console.error('[prismbar] 上报柱布局失败', error)
  }
}

/**
 * 点到了哪条柱。
 *
 * 用 `elementFromPoint` 而不是 DOM 事件：点击是 Rust 回传的坐标，
 * 走 DOM 就得在窗口收不到 `pointerup` 的前提下重新实现一遍命中判定。
 * 落在刻度上时没有归属，回落到第一条柱——整条边条都算入口（ADR-003 §2.2）。
 */
function moduleAt(x: number, y: number): string | null {
  const dpr = window.devicePixelRatio || 1
  const element = document.elementFromPoint(x / dpr, y / dpr)
  const column = element?.closest<HTMLElement>('[data-module]')
  return column?.dataset.module ?? columns.value[0]?.spec.module ?? null
}

async function onPointer(payload: PointerPayload) {
  const module = moduleAt(payload.x, payload.y)
  if (module === null) return

  if (payload.button === 'right') {
    await toggleTimer(module)
    return
  }

  try {
    await togglePanel(module)
  } catch (error) {
    console.error('[prismbar] 打开面板失败', error)
  }
}

/**
 * 柱体右键 = 该模块的 `onToggle`。计时模块按当前状态决定动作：
 * 未开始就开跑，在跑就暂停，暂停就继续（ADR-003 §2.1 的两动作点击）。
 *
 * 点到的柱没有 `onToggle`（兜底柱就是这种）时**顺延给第一条声明了 `onToggle` 的柱**：
 * 整条边条是同一个入口，右键落在兜底柱上没反应，用户只会当成坏了——而兜底柱恰恰是
 * 最外侧、最容易被右键点到的位置。判定只看 `bar.source`，不写死模块 id（AGENTS 铁律 17）。
 */
async function toggleTimer(moduleId: string) {
  const clicked = MODULES.find((entry) => entry.id === moduleId)
  const module =
    clicked?.bar.source === 'timer'
      ? clicked
      : MODULES.find((entry) => entry.bar.source === 'timer')
  if (module === undefined) return

  const status = timerState.value?.status
  try {
    timerState.value =
      status === 'running'
        ? await pauseTimer()
        : status === 'paused'
          ? await resumeTimer()
          : await startTimer()
    refreshColumns()
  } catch (error) {
    console.error('[prismbar] 计时切换失败', error)
  }
}

onMounted(async () => {
  // "连没连上后端"只看 ping，别把某条命令失败读成 IPC 断了。
  const ping = (async () => {
    try {
      return (await appPing('bar')).startsWith('pong:')
    } catch (error) {
      console.error('[prismbar] 后端未连通', error)
      return false
    }
  })()

  // 锚点与度量分两次读：它们管的是两件事，一个失败不该把另一个已经读到的值一起丢掉。
  try {
    edge.value = (await getAnchor()).edge
  } catch (error) {
    console.error('[prismbar] 读取窗口锚点失败', error)
  }

  // 读不到就按默认值先画着，1.5 秒后补问一次；补到了就补一次布局（厚度得跟着重算）
  if (!(await readMetrics())) later(RETRY_MS, () => void reloadMetrics())

  offline.value = !(await ping)
  if (offline.value) {
    // 同一条竞态：一次失败不代表真断了，1.5 秒后补问一次就收尾。
    // 不补的话，这个标记会挂到进程结束，柱体一直是灰的。
    later(RETRY_MS, () => {
      appPing('bar')
        .then((pong) => {
          if (pong.startsWith('pong:')) offline.value = false
        })
        .catch(() => undefined)
    })
  }

  try {
    timerState.value = await getTimerState()
  } catch (error) {
    console.error('[prismbar] 读取计时状态失败', error)
  }

  try {
    clockBoard.value = await getClockBoard()
    clockBar.value = clockBarNow()
  } catch (error) {
    console.error('[prismbar] 读取计时数据失败', error)
  }

  await syncLayout()

  // 计时数据只影响柱体颜色与高度，不改变窗口厚度：走 refreshColumns，不重报布局
  const applyTimer = (state: TimerView) => {
    timerState.value = state
    refreshColumns()
  }

  unlisteners.push(
    await listen<TimerView>(TIMER_STATE_CHANGED, (event) => applyTimer(event.payload)),
    await listen<TimerView>(TIMER_TICK, (event) => applyTimer(event.payload)),
    await listen<TimerView>(TIMER_PHASE_CHANGED, (event) => applyTimer(event.payload)),
  )

  // 拖动松手后由 Rust 吸附并广播：换边会改变柱条朝向，必须跟着重排；
  // 兜底柱宽度也是按边存的，所以还要重读度量再报一次布局
  unlisteners.push(
    await listen<WindowAnchor>('bar:anchor-changed', (event) => {
      edge.value = event.payload.edge
      void reloadMetrics()
    }),
  )

  // 兜底柱宽度变了 → 窗口厚度变了 → 柱布局要重报；
  // 缩放变了还要靠 Rust 重设窗口矩形（`ui_set_scale` 已经做了那一步）
  unlisteners.push(
    await listen<UiMetrics>('ui:metrics-changed', (event) => {
      metrics.value = event.payload
      // 事件本身就是一次成功的读：挂载时那次失败不该一直挡着上报
      metricsRead.value = true
      applyScale(event.payload.scale)
      void syncLayout()
    }),
  )

  unlisteners.push(
    await listen<PointerPayload>('bar:pointer', (event) => {
      void onPointer(event.payload)
    }),
  )

  unlisteners.push(
    await listen<ClockBoard>(CLOCK_CHANGED, (event) => {
      applyClock(event.payload)
    }),
  )

  // 计时的比例只随真实时间变化，没有后端事件可等：自己每秒重算一次填充。
  // 柱体条数不变，所以这里走 refreshColumns（只改 transform，不重设窗口）。
  clockTimer = window.setInterval(() => {
    if (clockBoard.value.barId === null) return
    clockBar.value = clockBarNow()
    refreshColumns()
  }, 1000)
})

onUnmounted(() => {
  for (const unlisten of unlisteners) unlisten()
  if (clockTimer !== null) window.clearInterval(clockTimer)
  for (const id of pendingTimers) window.clearTimeout(id)
  pendingTimers.clear()
})
</script>

<template>
  <BarRail :columns="columns" :edge="edge" :tick-width="metrics.tickWidth" :offline="offline" />
</template>
