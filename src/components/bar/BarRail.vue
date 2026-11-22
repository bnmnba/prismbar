<script setup lang="ts">
import { computed } from 'vue'
import { toneOf } from '../../modules/host/barSpec'
import { beginDrag } from '../../services/windowService'
import { isVertical as isVerticalEdge } from '../../types/anchor'
import type { BarEdge } from '../../types/anchor'
import type { BarColumn } from '../../types/bar'

const props = defineProps<{
  columns: BarColumn[]
  edge: BarEdge
  offline?: boolean
}>()

const emit = defineEmits<{ open: [module: string]; toggle: [module: string] }>()

const vertical = computed(() => isVerticalEdge(props.edge))

/** 松手时位移超过这个距离就算拖动而不是点击（与 Rust 侧阈值同一个口径）。 */
const DRAG_THRESHOLD = 3

let origin: { x: number; y: number } | null = null
let pointerId: number | null = null

/** 点到刻度上时没有归属，回落到第一条柱：整条边条都算入口。 */
function moduleAt(event: MouseEvent): string | null {
  const target = event.target as HTMLElement | null
  const column = target?.closest<HTMLElement>('[data-module]')
  return column?.dataset.module ?? props.columns[0]?.spec.module ?? null
}

/**
 * 按下即把拖动交给 Rust：它起线程跟着系统光标搬窗口，松手后自己吸附并广播锚点。
 * 前端算不了位移——这个窗口从不被激活，Chromium 只送点击，不送可靠的移动事件。
 */
function onPointerDown(event: PointerEvent) {
  if (event.button !== 0) return

  origin = { x: event.screenX, y: event.screenY }
  pointerId = event.pointerId
  void beginDrag().catch((error: unknown) => console.error('[prismbar] 启动拖动失败', error))
}

function onPointerUp(event: PointerEvent) {
  if (!origin || event.pointerId !== pointerId) return

  const dx = event.screenX - origin.x
  const dy = event.screenY - origin.y
  origin = null
  pointerId = null

  // 这一次是拖动，点击语义不触发
  if (Math.hypot(dx, dy) > DRAG_THRESHOLD) return

  const module = moduleAt(event)
  if (module !== null && module !== '') emit('open', module)
}

function onPointerCancel() {
  origin = null
  pointerId = null
}

/** 右键 = 该模块的「切换运行态」，直接执行、不弹菜单（ADR-003 §2.3）。 */
function onContextMenu(event: MouseEvent) {
  event.preventDefault()

  const module = moduleAt(event)
  if (module !== null && module !== '') emit('toggle', module)
}
</script>

<template>
  <div
    class="rail"
    :class="[vertical ? 'is-vertical' : 'is-horizontal', `is-${edge}`, { 'is-offline': offline }]"
    @pointerdown="onPointerDown"
    @pointerup="onPointerUp"
    @pointercancel="onPointerCancel"
    @contextmenu="onContextMenu"
  >
    <!-- 起点刻度（竖向在下 / 横向在左），DOM 里永远是第一个 -->
    <div class="tick" />

    <div class="columns">
      <div
        v-for="column in columns"
        :key="column.spec.module"
        class="column"
        :data-module="column.spec.module"
        :data-tone="toneOf(column.spec)"
        :style="{
          '--column-width': String(column.width),
          '--fill': String(column.spec.fill.value),
        }"
      >
        <div class="fill" />
        <div
          v-for="(layer, index) in column.spec.layers"
          :key="index"
          class="strip"
          :style="{
            '--strip-width': String(layer.width ?? 1),
            '--strip-value': String(layer.value),
          }"
        />
      </div>
    </div>

    <!-- 终点刻度（竖向在上 / 横向在右） -->
    <div class="tick" />
  </div>
</template>

<style scoped>
.rail {
  position: fixed;
  inset: 0;
  display: flex;
  cursor: pointer;
  touch-action: none;
  user-select: none;
  -webkit-user-select: none;
}

.rail.is-offline {
  box-shadow: inset 0 0 0 calc(1 * var(--vpx)) var(--alert);
}

/*
 * 竖向用 column-reverse：DOM 里第一个 tick 是起点，落到屏幕下方；
 * 横向用 row：起点在左。两个方向的「进度从 0 长到满」都不需要额外分支。
 */
.is-vertical {
  flex-direction: column-reverse;
}

.is-horizontal {
  flex-direction: row;
}

/* 起点 / 终点刻度：2 vpx 的低亮度实心块，跨满整条边条的厚度 */
.is-vertical .tick {
  flex: 0 0 calc(2 * var(--vpx));
  width: 100%;
  background: var(--tick-fill);
}

.is-horizontal .tick {
  flex: 0 0 calc(2 * var(--vpx));
  height: 100%;
  background: var(--tick-fill);
}

.columns {
  display: flex;
  flex: 1 1 auto;
  gap: calc(2 * var(--vpx));
  min-width: 0;
  min-height: 0;
}

.is-vertical .columns {
  flex-direction: row;
}

.is-horizontal .columns {
  flex-direction: column;
}

/* 一条柱：宽度是「垂直于边」的那一维，由模块声明（ADR-011 §2.3） */
.column {
  position: relative;
  flex: 0 0 calc(var(--column-width) * var(--vpx));
  overflow: hidden;
  background: var(--track-fill);
}

.is-vertical .column {
  height: 100%;
}

.is-horizontal .column {
  width: 100%;
}

/* 填充长 = 已过比例：只动 transform，不触发布局（ADR-001 §3 R3） */
.fill {
  position: absolute;
  inset: 0;
  transform: scaleY(var(--fill));
  transform-origin: bottom;
  transition: transform 1s linear;
  will-change: transform;
}

.is-horizontal .fill {
  transform: scaleX(var(--fill));
  transform-origin: left;
}

.column[data-tone='focus'] .fill {
  background: var(--phase-focus);
}

.column[data-tone='short_break'] .fill {
  background: var(--phase-short-break);
}

.column[data-tone='long_break'] .fill {
  background: var(--phase-long-break);
}

/* 暂停：降饱和。3 vpx 宽画不出虚线断口，故只做褪色（ADR-003 §2.7） */
.column[data-tone='paused'] .fill {
  background: var(--phase-paused);
  filter: saturate(0.2) brightness(0.9);
}

.column[data-tone='idle'] .fill {
  background: var(--phase-idle);
}

.column:hover {
  filter: brightness(1.2);
}

/* 模块装饰层：柱内一条更细的分段，贴屏幕内侧，宿主绘制（ADR-003 §2.5） */
.strip {
  position: absolute;
  transform: scaleY(var(--strip-value));
  transform-origin: bottom;
  background: var(--strip-fill);
  pointer-events: none;
}

.is-vertical .strip {
  top: 0;
  bottom: auto;
  height: 100%;
  width: calc(var(--strip-width) * var(--vpx));
  transform-origin: bottom;
}

.is-right .strip {
  left: 0;
}

.is-left .strip {
  right: 0;
}

.is-horizontal .strip {
  left: 0;
  width: 100%;
  height: calc(var(--strip-width) * var(--vpx));
  transform: scaleX(var(--strip-value));
  transform-origin: left;
}

.is-top .strip {
  bottom: 0;
}

.is-bottom .strip {
  top: 0;
}
</style>
