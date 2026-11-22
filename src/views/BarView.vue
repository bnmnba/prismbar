<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref } from 'vue'
import { listen } from '@tauri-apps/api/event'
import type { UnlistenFn } from '@tauri-apps/api/event'
import BarRail from '../components/bar/BarRail.vue'
import { clampSpec } from '../modules/host/barSpec'
import { appPing } from '../services/systemService'
import { getAnchor } from '../services/windowService'
import type { WindowAnchor } from '../types/anchor'
import type { BarSpec } from '../types/bar'

/**
 * M1 样本 spec：进渲染前一律过 `clampSpec`，与将来模块推来的数据走同一条路。
 * M2 起这个值由计时模块（Rust TimerState）提供，前端不持有任何计时真相。
 */
const spec = ref<BarSpec>(
  clampSpec({
    version: 1,
    owner: 'timer',
    fill: { value: 0.38, color: 'phase' },
    layers: [],
    label: { kind: 'minutes', value: 16 },
    phase: 'focus',
    paused: false,
    revision: 1,
  }),
)

const anchor = ref<WindowAnchor | null>(null)
const offline = ref(false)

let unlisten: UnlistenFn | null = null

onMounted(async () => {
  try {
    const [next, pong] = await Promise.all([getAnchor(), appPing('bar')])
    anchor.value = next
    if (!pong.startsWith('pong:')) offline.value = true
  } catch (error) {
    // 连不上后端时窗口内侧画一条红边，一眼看出 IPC 断了
    offline.value = true
    console.error('[prismbar] 后端未连通', error)
  }

  // 拖动松手后由 Rust 吸附并广播：换边会改变柱体朝向，必须跟着重排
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

const edge = computed(() => anchor.value?.edge ?? 'right')
const thickness = computed(() => anchor.value?.thickness ?? 14)
const padAlong = computed(() => anchor.value?.padAlong ?? 24)

/** 14px 宽放不下两位数分钟，故厚度 ≥ 12 才显示（ADR-003 §2.7）。 */
const showLabel = computed(
  () => (anchor.value?.label ?? 'minutes') === 'minutes' && thickness.value >= 12,
)

function onPrimary() {
  // M1.5：打开悬浮面板（宿主默认行为）
  console.info('[prismbar] 主操作：打开面板（M1.5 接入）')
}

function onSecondary() {
  // M2：暂停/继续（计时模块的 onSecondary）
  console.info('[prismbar] 次操作：暂停/继续（M2 接入）')
}
</script>

<template>
  <div class="bar-view" :class="{ 'is-offline': offline }">
    <BarRail
      :spec="spec"
      :edge="edge"
      :thickness="thickness"
      :pad-along="padAlong"
      :show-label="showLabel"
      @primary="onPrimary"
      @secondary="onSecondary"
    />
  </div>
</template>

<style scoped>
.bar-view {
  position: fixed;
  inset: 0;
}

/* IPC 断开的可视信号：内侧一条 2px 红边 */
.bar-view.is-offline::after {
  content: '';
  position: fixed;
  top: 0;
  bottom: 0;
  left: 0;
  width: 2px;
  background: #ff4d4f;
}
</style>
