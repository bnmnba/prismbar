<script setup lang="ts">
import { computed, onMounted, ref } from 'vue'
import BarRail from '../components/bar/BarRail.vue'
import { useBar } from '../composables/useBar'
import { appPing } from '../services/systemService'
import { getAnchor } from '../services/windowService'
import type { WindowAnchor } from '../types/anchor'
import type { TimerPhase } from '../types/timer'

// M0 冒烟样本：M2 起 remainingSeconds / totalSeconds / phase 全部来自 Rust 的 timer_get_state，
// 前端不得持有除 ratio 与 phase 之外的计时真相（AGENTS.md 铁律 1、§5）。
const sample = ref({
  remainingSeconds: 930,
  totalSeconds: 1500,
  phase: 'focus' as TimerPhase,
  paused: false,
})

const { ratio, minutes, phase, paused } = useBar(() => sample.value)

const anchor = ref<WindowAnchor | null>(null)
const offline = ref(false)

onMounted(async () => {
  try {
    const [, pong] = await Promise.all([
      getAnchor().then((next) => {
        anchor.value = next
      }),
      appPing('bar'),
    ])
    if (!pong.startsWith('pong:')) offline.value = true
  } catch (error) {
    // 连不上后端时在窗口内侧画一条红边，便于一眼看出 IPC 断了
    offline.value = true
    console.error('[onering] 后端未连通', error)
  }
})

const edge = computed(() => anchor.value?.edge ?? 'right')
const thickness = computed(() => anchor.value?.thickness ?? 14)

function onToggle() {
  // M2 接 timer_start / timer_pause
  console.info('[onering] toggle')
}

function onMenu() {
  // M1 接右键菜单
  console.info('[onering] menu')
}
</script>

<template>
  <div class="bar-view" :class="{ 'is-offline': offline }">
    <BarRail
      :ratio="ratio"
      :minutes="minutes"
      :phase="phase"
      :paused="paused"
      :edge="edge"
      :thickness="thickness"
      :pad-along="anchor?.padAlong ?? 24"
      :show-label="(anchor?.label ?? 'minutes') === 'minutes' && thickness >= 12"
      @toggle="onToggle"
      @menu="onMenu"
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
