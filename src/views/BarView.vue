<script setup lang="ts">
import { onMounted, onUnmounted, ref } from 'vue'
import { listen } from '@tauri-apps/api/event'
import type { UnlistenFn } from '@tauri-apps/api/event'
import BarRail from '../components/bar/BarRail.vue'
import { buildColumns, MODULES } from '../modules/host/demoModules'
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

const metrics = ref<UiMetrics>(DEFAULT_METRICS)
const columns = ref<BarColumn[]>(buildColumns(MODULES, DEFAULT_METRICS.guardWidth))
const offline = ref(false)
/** 柱体要画的运行时数据：进度、阶段、暂停。Rust 是唯一来源（ADR-004 §7）。 */
const timerState = ref<TimerView | null>(null)

const edge = ref<BarEdge>('right')

const unlisteners: UnlistenFn[] = []

/**
 * 只重算渲染用的柱（不碰窗口厚度）。1Hz 刷新走这条，避免每秒重设一次窗口几何。
 */
function refreshColumns() {
  columns.value = buildColumns(MODULES, metrics.value.guardWidth, timerState.value)
}

/**
 * 重建柱布局并上报。顺序 = 模块在面板里的顺序，兜底柱恒在最后。
 * 窗口厚度是 `Σ 柱宽`（无缝隙），由 Rust 派生后重设窗口；返回值是夹过的宽度，
 * 以它为准——柱宽越界时状态跟着宿主走，不留第二份真相。
 */
async function syncLayout() {
  refreshColumns()
  const next = columns.value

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
  try {
    const [nextAnchor, nextMetrics, pong] = await Promise.all([
      getAnchor(),
      getMetrics(),
      appPing('bar'),
    ])
    edge.value = nextAnchor.edge
    metrics.value = nextMetrics
    applyScale(nextMetrics.scale)
    if (!pong.startsWith('pong:')) offline.value = true
  } catch (error) {
    // 连不上后端时窗口内侧画一条红边，一眼看出 IPC 断了
    offline.value = true
    console.error('[prismbar] 后端未连通', error)
  }

  try {
    timerState.value = await getTimerState()
  } catch (error) {
    console.error('[prismbar] 读取计时状态失败', error)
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

  // 拖动松手后由 Rust 吸附并广播：换边会改变柱条朝向，必须跟着重排
  unlisteners.push(
    await listen<WindowAnchor>('bar:anchor-changed', (event) => {
      edge.value = event.payload.edge
    }),
  )

  // 兜底柱宽度变了 → 窗口厚度变了 → 柱布局要重报；
  // 缩放变了还要靠 Rust 重设窗口矩形（`ui_set_scale` 已经做了那一步）
  unlisteners.push(
    await listen<UiMetrics>('ui:metrics-changed', (event) => {
      metrics.value = event.payload
      applyScale(event.payload.scale)
      void syncLayout()
    }),
  )

  unlisteners.push(
    await listen<PointerPayload>('bar:pointer', (event) => {
      void onPointer(event.payload)
    }),
  )
})

onUnmounted(() => {
  for (const unlisten of unlisteners) unlisten()
})
</script>

<template>
  <BarRail :columns="columns" :edge="edge" :tick-width="metrics.tickWidth" :offline="offline" />
</template>
