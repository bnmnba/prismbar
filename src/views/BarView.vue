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
 * 启动读取的补问间隔（毫秒），按顺序用掉即放弃。
 *
 * 先快后慢：第一次失败几乎总是"宿主的 `manage` 还没跑"，那件事在几百毫秒内就结束了，
 * 等 1.5 秒才重问纯属白等——而柱窗口要等第一次 `bar_set_layout` 才显示，这段等待直接
 * 变成用户看到的"好久才出现"。真赶上慢启动（Defender 首扫）也有后面的 1.5 秒兜着。
 */
const STARTUP_RETRY_MS = [200, 600, 1500]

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
  // 只读一次时钟：分两次读，正好卡在整秒边界上会出现"进度是这一秒、revision 是下一秒"。
  const now = Date.now()
  const state = barStateOf(clockBoard.value, now)
  return state === null ? null : { ...state, revision: Math.floor(now / 1000) }
}

/**
 * 计时的填充随真实时间推进，自己在每个整秒重算一次。
 *
 * 用"到下一个整秒还有多久"的 `setTimeout` 续自己，而不是 `setInterval(1000)`：
 * 后者的相位定在挂载那一刻（可能是每分钟的第 .37 秒），既与墙上时钟差半拍，又会随每轮
 * 的调度延迟累积漂移。于是柱体的推进和面板上的数字（Rust 每到整秒发 `timer:tick`）
 * 各走各的，看得到"一秒里动两次、下一秒不动"。每轮都按 `Date.now()` 重新算，误差不累积。
 */
function scheduleClockTick() {
  // `+1` 是防"早到"：落到整秒之后 1 ms 就不会读到上一秒，否则这一轮白跑。
  const wait = 1001 - (Date.now() % 1000)

  clockTimer = window.setTimeout(() => {
    if (clockBoard.value.barId !== null) {
      clockBar.value = clockBarNow()
      refreshColumns()
    }
    scheduleClockTick()
  }, wait)
}

/**
 * 起点让位（vpx）：起点段里放等边三角要的那段透明区。
 *
 * 它**恒留**，不随三角出现与否变。以前是"有三角才留"，于是三角一出现就把柱顶走
 * `0.866 × 柱厚 − tickWidth`（实机回执：橙色三角出现时整个柱体被顶着移动）。
 * 现在这段永远在，三角只是填进本来就空着的地方，柱的长度与位置一动不动，
 * 开始 / 暂停也不再改窗口几何。
 *
 * 只有「可能有三角」的柱才需要这段：计时柱按状态给 `startable`（`true` / `false`），
 * 别的柱压根没有这个字段。判"有没有"看的是字段在不在，**不看它的值**——
 * 后者正是随状态翻转的那个东西。
 */
function leadOf(cols: BarColumn[]): number {
  if (!cols.some((column) => column.spec.startable !== undefined)) return 0

  const thickness = cols.reduce((sum, column) => sum + column.width, 0)
  return Math.max(0, Math.ceil(0.866 * thickness - metrics.value.tickWidth))
}

/** 上一次真正上报的让位。`null` = 还没报过（度量未知时的默认值不作数）。 */
let reportedLead: number | null = null

/**
 * 正在上报中的让位，`null` = 没在报。
 *
 * 它是防递归的闸门：`reportedLead` 要等 `bar_set_layout` 返回才更新，等待期间再判一次，
 * 同一个值会"看起来还没报过"，于是又报一次——而一次上报开头又要重算柱，重算又判让位。
 * 两次互相触发就是同步递归（实机表现：点一下开始，渲染进程卡死、内存一路涨）。
 */
let leadInFlight: number | null = null

/** 上一次真正交给渲染的柱长什么样。`''` = 还没渲染过。 */
let renderedKey = ''

/**
 * 柱体的「视觉指纹」：指纹相同，画出来就一模一样。
 *
 * 整体序列化而不是逐字段比对，是为了以后给 `BarSpec` 加字段时不必记得回来同步这里——
 * 新字段自动落进指纹。唯一剔掉的是 `revision`：它每秒都变，却不出现在 DOM 上。
 */
function visualKeyOf(cols: BarColumn[]): string {
  return cols
    .map((column) => JSON.stringify({ ...column, spec: { ...column.spec, revision: 0 } }))
    .join('|')
}

/** 只重算渲染用的柱，**不碰窗口几何**，也不做任何上报判定。 */
function rebuildColumns(): BarColumn[] {
  const next = buildColumns(
    MODULES,
    metrics.value.guardWidth,
    timerState.value,
    clockBar.value,
  )

  // 画面上什么都没变就不换引用：进度是 1% 一步（ADR-003 §2.5），一根 25 分钟的柱
  // 有 14 秒是"这一步还没走完"，那 14 次重算不该让 Vue 重新渲染一遍柱体。
  // `revision` 每秒都变，但它不参与渲染，比对时剔掉（见 `visualKeyOf`）。
  const key = visualKeyOf(next)
  if (key === renderedKey) return columns.value

  renderedKey = key
  columns.value = next
  return next
}

/**
 * 让位变了才重报布局。它只随柱宽与 `tickWidth` 变——三角出现与否都是同一段
 * （ADR-003 §2.2），所以开始 / 暂停走不到这里，也就不会去动窗口。
 *
 * 留它是为了**柱数变化**（计时柱上柱 / 取消上柱、设置页改兜底宽度）时不必每条路径
 * 都记得自己上报一次。判据里带上 `leadInFlight`：正在报的那个值不算"变了"，
 * 否则就是上面说的那条递归。
 */
function syncLeadIfChanged() {
  if (reportedLead === null || !metricsRead.value) return

  const lead = leadOf(columns.value)
  if (lead === reportedLead || lead === leadInFlight) return

  void syncLayout()
}

/**
 * 重算柱并检查让位。所有事件回调走这条——它是视觉刷新唯一入口。
 */
function refreshColumns() {
  rebuildColumns()
  syncLeadIfChanged()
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

/** 读一次番茄钟状态。读不到返回 `false`，由 `loadStartup` 决定补问。 */
async function readTimerState(): Promise<boolean> {
  try {
    timerState.value = await getTimerState()
    return true
  } catch (error) {
    console.error('[prismbar] 读取计时状态失败', error)
    return false
  }
}

/** 读一次计时板（哪条上柱 + 锚点/时长）。读不到返回 `false`。 */
async function readClockBoard(): Promise<boolean> {
  try {
    clockBoard.value = await getClockBoard()
    clockBar.value = clockBarNow()
    return true
  } catch (error) {
    console.error('[prismbar] 读取计时数据失败', error)
    return false
  }
}

/**
 * 启动读取：度量、计时状态、计时板三件事都要。
 *
 * 三件分开读、任一失败就整轮重来，是因为它们各自都会让柱体"缺一块"：度量缺了算不出窗口
 * 厚度，计时状态缺了柱体没颜色，计时板缺了**整条计时柱不存在**（ADR-013 §3）——而这三条
 * 读都是一次性的，失败一次就再没有别的地方会补（之前只给度量与 ping 写了补问）。
 *
 * 它们同一次全失败是正常的：柱窗的页面在宿主 `app.manage()` 之前就能跑起来（Tauri 先建
 * 窗口、后跑 setup），那时每条命令都报 "state not managed"。所以补问按 `STARTUP_RETRY_MS`
 * 先快后慢地来，而不是一律等 1.5 秒。
 *
 * 只有三件都到位才上报布局：窗口厚度 = `Σ 柱宽`，拿"没有计时柱"的列去报会把厚度设小，
 * 之后又没有任何路径改回来。真的一次都读不全，才按已知的那部分报一次——至少能用。
 */
async function loadStartup(attempt = 1): Promise<void> {
  const [metricsOk, timerOk, clockOk] = await Promise.all([
    readMetrics(),
    readTimerState(),
    readClockBoard(),
  ])

  if (metricsOk && timerOk && clockOk) {
    await syncLayout()
    return
  }

  const delay = STARTUP_RETRY_MS[attempt - 1]
  if (delay === undefined) {
    console.error('[prismbar] 启动数据未读全，按已知部分上报柱布局')
    await syncLayout()
    return
  }

  later(delay, () => void loadStartup(attempt + 1))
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
  // 用 `rebuildColumns` 而不是 `refreshColumns`：后者会再判一次让位，等于自己触发自己。
  const next = rebuildColumns()

  if (!metricsRead.value) {
    console.error('[prismbar] 界面度量未知，本轮不上报柱布局')
    return
  }

  const lead = leadOf(next)
  leadInFlight = lead

  try {
    const applied = await setLayout(next.map((column) => column.width), lead)
    // 记「算出来的」而不是夹过的：让位被夹说明布局顶到了上限，这时再报也是同一个值，
    // 不会因为和 DOM 的实际三角宽不等而每秒重设窗口。
    reportedLead = lead
    columns.value = next.map((column, index) => ({
      ...column,
      width: applied.widths[index] ?? column.width,
    }))
  } catch (error) {
    console.error('[prismbar] 上报柱布局失败', error)
  } finally {
    if (leadInFlight === lead) leadInFlight = null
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

  // 锚点单独读：它只决定柱条朝向，读不到就按默认边画着；
  // 度量、计时状态、计时板都在 `loadStartup` 里读，那三件缺一件就得补问。
  try {
    edge.value = (await getAnchor()).edge
  } catch (error) {
    console.error('[prismbar] 读取窗口锚点失败', error)
  }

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

  // 计时的比例只随真实时间变化，没有后端事件可等：自己在每个整秒重算一次填充。
  // 柱体条数不变，所以这里走 refreshColumns（只改 transform，不重设窗口）。
  scheduleClockTick()

  // 事件先挂、数据后读：`loadStartup` 可能要补问一两秒，这期间的
  // `timer:tick`、`clock:changed` 不该因为"还没订阅"被丢掉。
  void loadStartup()
})

onUnmounted(() => {
  for (const unlisten of unlisteners) unlisten()
  // 只清当前这一颗：回调里是先续下一颗再返回，所以这里拿到的永远是"下一颗"的 id。
  if (clockTimer !== null) window.clearTimeout(clockTimer)
  for (const id of pendingTimers) window.clearTimeout(id)
  pendingTimers.clear()
})
</script>

<template>
  <BarRail :columns="columns" :edge="edge" :tick-width="metrics.tickWidth" :offline="offline" />
</template>
