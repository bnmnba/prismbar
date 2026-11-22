<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref } from 'vue'
import { listen } from '@tauri-apps/api/event'
import type { UnlistenFn } from '@tauri-apps/api/event'
import BarRail from '../components/bar/BarRail.vue'
import { clampColumns } from '../modules/host/barSpec'
import { appPing } from '../services/systemService'
import { getScale } from '../services/uiService'
import { getAnchor, setLayout } from '../services/windowService'
import type { BarEdge, WindowAnchor } from '../types/anchor'
import type { BarColumn } from '../types/bar'

/**
 * M1 样本柱：**整个仓库里唯一的假数据**。
 * M1.5 起改由模块清单提供（每个声明 `bar.renders` 的模块贡献一条柱，ADR-002 §2.6）。
 * 进渲染前一律过 `clampColumns`，与将来模块推来的数据走同一条路。
 */
const columns = ref<BarColumn[]>(
  clampColumns([
    {
      width: 3,
      spec: {
        version: 2,
        module: 'timer',
        fill: { value: 0.38, color: 'phase' },
        layers: [],
        phase: 'focus',
        paused: false,
        revision: 1,
      },
    },
    {
      width: 2,
      spec: {
        version: 2,
        module: 'demo',
        fill: { value: 0.72, color: 'phase' },
        layers: [],
        phase: 'short_break',
        paused: false,
        revision: 1,
      },
    },
  ]),
)

const anchor = ref<WindowAnchor | null>(null)
const offline = ref(false)

const edge = computed<BarEdge>(() => anchor.value?.edge ?? 'right')

let unlisten: UnlistenFn | null = null

/** CSS 侧只认 `--ui-scale`；Rust 侧用同一个数算物理像素，两边不会对不上（ADR-011 §2.2）。 */
function applyScale(scale: number) {
  const safe = Number.isFinite(scale) && scale > 0 ? scale : 1
  document.documentElement.style.setProperty('--ui-scale', String(safe))
}

onMounted(async () => {
  try {
    const [next, scale, pong] = await Promise.all([getAnchor(), getScale(), appPing('bar')])
    anchor.value = next
    applyScale(scale)
    if (!pong.startsWith('pong:')) offline.value = true
  } catch (error) {
    // 连不上后端时窗口内侧画一条红边，一眼看出 IPC 断了
    offline.value = true
    console.error('[prismbar] 后端未连通', error)
  }

  // 柱宽先报给宿主：窗口厚度 = Σ 柱宽 + 间隙，窗口尺寸由 Rust 重算
  try {
    const applied = await setLayout(columns.value.map((column) => column.width))
    columns.value = columns.value.map((column, index) => ({
      ...column,
      width: applied.widths[index] ?? column.width,
    }))
  } catch (error) {
    console.error('[prismbar] 上报柱布局失败', error)
  }

  // 拖动松手后由 Rust 吸附并广播：换边会改变柱条朝向，必须跟着重排
  try {
    unlisten = await listen<WindowAnchor>('bar:anchor-changed', (event) => {
      anchor.value = event.payload
    })
  } catch (error) {
    console.error('[prismbar] 订阅锚点变化失败', error)
  }
})

onUnmounted(() => {
  unlisten?.()
})

function onOpen(module: string) {
  // M1.5：打开悬浮面板并切到该模块（panel 窗口还不存在）
  console.info(`[prismbar] 左键：打开面板并切到 ${module}`)
}

function onToggle(module: string) {
  // M2：该模块的 onToggle（计时模块 = 暂停/继续）
  console.info(`[prismbar] 右键：${module} 的 onToggle`)
}
</script>

<template>
  <BarRail
    :columns="columns"
    :edge="edge"
    :offline="offline"
    @open="onOpen"
    @toggle="onToggle"
  />
</template>
