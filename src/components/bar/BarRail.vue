<script setup lang="ts">
import { computed } from 'vue'
import type { BarEdge } from '../../types/anchor'
import type { TimerPhase } from '../../types/timer'

const props = defineProps<{
  ratio: number
  minutes: number
  phase: TimerPhase
  paused: boolean
  edge: BarEdge
  thickness: number
  padAlong: number
  showLabel: boolean
}>()

const emit = defineEmits<{ toggle: []; menu: [] }>()

const isVertical = computed(() => props.edge === 'left' || props.edge === 'right')

const style = computed(() => ({
  '--ratio': String(props.ratio),
  '--thickness': `${props.thickness}px`,
  '--pad-along': `${props.padAlong}px`,
}))
</script>

<template>
  <div
    class="bar-root"
    :class="`edge-${edge}`"
    :style="style"
    @click="emit('toggle')"
    @contextmenu.prevent="emit('menu')"
  >
    <div class="rail" :class="[isVertical ? 'is-vertical' : 'is-horizontal', `is-${edge}`]">
      <div class="fill" :data-phase="paused ? 'paused' : phase" />
      <span v-if="showLabel" class="label">{{ minutes }}</span>
    </div>
  </div>
</template>

<style scoped>
.bar-root {
  position: fixed;
  inset: 0;
  background: transparent;
  cursor: pointer;
  user-select: none;
  -webkit-user-select: none;
}

.bar-root:active .rail {
  filter: brightness(1.15);
}

/* 轨道：透明窗口里唯一需要“看得见”的底 */
.rail {
  position: absolute;
  background: var(--track-fill);
  box-shadow: inset 0 0 0 1px var(--track-edge);
  border-radius: var(--radius-bar);
  overflow: hidden;
}

.is-vertical {
  top: var(--pad-along);
  bottom: var(--pad-along);
  width: var(--thickness);
}

.is-vertical.is-right {
  right: 0;
}

.is-vertical.is-left {
  left: 0;
}

.is-horizontal {
  left: var(--pad-along);
  right: var(--pad-along);
  height: var(--thickness);
}

.is-horizontal.is-top {
  top: 0;
}

.is-horizontal.is-bottom {
  bottom: 0;
}

/* 柱高 ∝ 剩余：只动 transform，不触发布局（ADR-001 §3 R3） */
.fill {
  position: absolute;
  inset: 0;
  transition: transform 1s linear;
  will-change: transform;
}

.is-vertical .fill {
  transform: scaleY(var(--ratio));
  transform-origin: bottom;
}

.is-horizontal .fill {
  transform: scaleX(var(--ratio));
  transform-origin: left;
}

.fill[data-phase='focus'] {
  background: var(--phase-focus);
}

.fill[data-phase='short_break'] {
  background: var(--phase-short-break);
}

.fill[data-phase='long_break'] {
  background: var(--phase-long-break);
}

.fill[data-phase='paused'] {
  background: var(--phase-paused);
}

/* 剩余分钟：贴在柱体顶端，故始终落在有颜色的填充上，用深色字 */
.label {
  position: absolute;
  left: 50%;
  translate: -50% 0;
  writing-mode: vertical-rl;
  text-orientation: upright;
  font: var(--font-bar);
  color: #201704;
  pointer-events: none;
}

.is-vertical .label {
  top: calc((1 - var(--ratio)) * 100% + 3px);
}

.is-horizontal .label {
  top: 50%;
  translate: 0 -50%;
  left: calc(var(--ratio) * 100% - 14px);
  writing-mode: horizontal-tb;
}
</style>
