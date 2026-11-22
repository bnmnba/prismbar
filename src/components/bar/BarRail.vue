<script setup lang="ts">
import { computed, ref } from 'vue'
import { useBar } from '../../composables/useBar'
import { beginDrag } from '../../services/windowService'
import type { BarEdge } from '../../types/anchor'
import type { BarSpec } from '../../types/bar'

const props = defineProps<{
  spec: BarSpec
  edge: BarEdge
  thickness: number
  padAlong: number
  showLabel: boolean
}>()

const emit = defineEmits<{ primary: []; secondary: [] }>()

const root = ref<HTMLElement | null>(null)

/** spec → 视图数据只在这一处转换（composable），组件不重复算。 */
const { fill, minutes, phase, paused } = useBar(() => props.spec)

const isVertical = computed(() => props.edge === 'left' || props.edge === 'right')

/** ADR-003 §2.1：capH = max(8, round(thickness * 0.8))，thickness 14 → 11。 */
const capHeight = computed(() => Math.max(8, Math.round(props.thickness * 0.8)))

/** 填充色键：暂停优先，其次是"未占柱"的灰块。 */
const tone = computed(() => {
  if (paused.value) return 'paused'
  return props.spec.fill.color === 'idle' ? 'idle' : phase.value
})

const style = computed(() => ({
  '--thickness': `${props.thickness}px`,
  '--pad-along': `${props.padAlong}px`,
  '--cap-h': `${capHeight.value}px`,
  '--fill': String(fill.value),
}))

/**
 * 次区 = 末端三角 + 向外的 padAlong。
 * 三角可见面积只有 14×11，热区必须靠这段本来就是留白的空间托住（ADR-003 §2.2）。
 */
function isSecondaryZone(event: PointerEvent): boolean {
  const box = root.value?.getBoundingClientRect()
  if (!box) return false

  const along = isVertical.value ? event.clientY - box.top : event.clientX - box.left
  const total = isVertical.value ? box.height : box.width

  return along >= total - (capHeight.value + props.padAlong)
}

/** 松手时位移超过这个距离就算拖动而不是点击（与 Rust 侧的阈值同一个口径）。 */
const DRAG_THRESHOLD = 3

let origin: { x: number; y: number } | null = null
let pointerId: number | null = null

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

  if (isSecondaryZone(event)) emit('secondary')
  else emit('primary')
}

function onPointerCancel() {
  origin = null
  pointerId = null
}

/** 右键菜单在 M1.5 接（ADR-006 没有对应命令之前不做空壳）。这里只挡掉 WebView 的默认菜单。 */
function onContextMenu(event: MouseEvent) {
  event.preventDefault()
}
</script>

<template>
  <div
    ref="root"
    class="bar-root"
    :class="[isVertical ? 'is-vertical' : 'is-horizontal', `is-${edge}`]"
    :style="style"
    @pointerdown="onPointerDown"
    @pointerup="onPointerUp"
    @pointercancel="onPointerCancel"
    @contextmenu="onContextMenu"
  >
    <div class="bar">
      <div class="cap cap-start" />
      <div class="track">
        <div class="fill" :data-phase="tone" />
        <div
          v-for="(layer, index) in spec.layers"
          :key="index"
          class="strip"
          :data-side="layer.side"
          :style="{ '--strip-width': `${layer.width ?? 3}px`, '--strip-value': String(layer.value) }"
        />
        <span v-if="showLabel && minutes !== null" class="label">{{ minutes }}</span>
      </div>
      <div class="cap cap-end" />
    </div>
  </div>
</template>

<style scoped>
.bar-root {
  position: fixed;
  inset: 0;
  display: flex;
  cursor: pointer;
  touch-action: none;
  user-select: none;
  -webkit-user-select: none;
}

/* 竖向：柱子贴左/右，沿 Y 生长；两端 padAlong 是热区，不是装饰 */
.is-vertical {
  flex-direction: column;
  padding-block: var(--pad-along);
}

.is-vertical.is-right {
  align-items: flex-end;
}

.is-vertical.is-left {
  align-items: flex-start;
}

.is-horizontal {
  flex-direction: row;
  padding-inline: var(--pad-along);
}

.is-horizontal.is-top {
  align-items: flex-start;
}

.is-horizontal.is-bottom {
  align-items: flex-end;
}

.bar {
  position: relative;
  display: flex;
  flex: 1 1 auto;
  min-width: 0;
  min-height: 0;
  filter: drop-shadow(0 0 6px rgb(0 0 0 / 0.35));
}

.is-vertical .bar {
  flex-direction: column;
  width: var(--thickness);
}

.is-horizontal .bar {
  flex-direction: row;
  height: var(--thickness);
}

/* 三角端头：形为热区，不再承载阶段（ADR-003 §2.5） */
.cap {
  flex: 0 0 var(--cap-h);
  background: var(--cap-fill);
}

.is-vertical .cap-start {
  clip-path: polygon(0 0, 100% 0, 50% 100%);
}

.is-vertical .cap-end {
  clip-path: polygon(50% 0, 100% 100%, 0 100%);
}

.is-horizontal .cap-start {
  clip-path: polygon(0 0, 100% 50%, 0 100%);
}

.is-horizontal .cap-end {
  clip-path: polygon(100% 0, 0 50%, 100% 100%);
}

.bar-root:hover .cap {
  background: var(--cap-fill-hover);
}

.track {
  position: relative;
  flex: 1 1 auto;
  min-width: 0;
  min-height: 0;
  overflow: hidden;
  background: var(--track-fill);
  box-shadow: inset 0 0 0 1px var(--track-edge);
}

/* 柱高 = 已过比例：只动 transform，不触发布局（ADR-001 §3 R3） */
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

.fill[data-phase='focus'] {
  background: var(--phase-focus);
}

.fill[data-phase='short_break'] {
  background: var(--phase-short-break);
}

.fill[data-phase='long_break'] {
  background: var(--phase-long-break);
}

/* 暂停：降饱和 + 虚线断口，不做闪烁（ADR-003 §2.7） */
.fill[data-phase='paused'] {
  background: repeating-linear-gradient(
    180deg,
    var(--phase-paused) 0 6px,
    transparent 6px 10px
  );
}

.fill[data-phase='idle'] {
  background: var(--phase-idle);
}

/* 模块装饰层：只有声明式 edge-strip，宿主绘制（ADR-003 §2.3） */
.strip {
  position: absolute;
  bottom: 0;
  height: 100%;
  width: var(--strip-width);
  transform: scaleY(var(--strip-value));
  transform-origin: bottom;
  background: var(--strip-fill);
  pointer-events: none;
}

.is-vertical.is-right .strip[data-side='in'] {
  left: 0;
}

.is-vertical.is-right .strip[data-side='out'] {
  right: 0;
}

.is-vertical.is-left .strip[data-side='in'] {
  right: 0;
}

.is-vertical.is-left .strip[data-side='out'] {
  left: 0;
}

.is-horizontal .strip {
  left: 0;
  width: 100%;
  height: var(--strip-width);
  transform: scaleX(var(--strip-value));
  transform-origin: left;
}

.is-horizontal .strip[data-side='in'] {
  top: 0;
}

.is-horizontal .strip[data-side='out'] {
  bottom: 0;
}

/* 剩余分钟：贴在柱体起点（下端）而不是移动的填充顶端，
   免得数字每 tick 跟着边界跳，也保证永远落在有颜色的填充上（深色字才读得出来）。 */
.label {
  position: absolute;
  left: 50%;
  translate: -50% 0;
  writing-mode: vertical-rl;
  text-orientation: upright;
  font: var(--font-bar);
  color: var(--label-on-fill);
  letter-spacing: 0;
  pointer-events: none;
}

.is-vertical .label {
  bottom: 4px;
}

.is-horizontal .label {
  top: 50%;
  translate: 0 -50%;
  left: 4px;
  writing-mode: horizontal-tb;
}
</style>
