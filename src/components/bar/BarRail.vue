<script setup lang="ts">
import { computed } from 'vue'
import { toneOf } from '../../modules/host/barSpec'
import { pointerDown } from '../../services/windowService'
import { isVertical as isVerticalEdge } from '../../types/anchor'
import type { BarEdge } from '../../types/anchor'
import type { BarColumn } from '../../types/bar'

const props = defineProps<{
  columns: BarColumn[]
  edge: BarEdge
  /** 起点 / 终点刻度的宽度（vpx）。只影响柱条内部的视觉刻度（ADR-003 §2.2）。 */
  tickWidth: number
  offline?: boolean
}>()

const vertical = computed(() => isVerticalEdge(props.edge))

/**
 * 按下就把指针交给 Rust：之后拖动、松手吸附、以及「没移动就算点击」都在那边判定。
 *
 * 这里只做一件事——把左右键区分开。判定结果通过 `bar:pointer` 回来，
 * 那时才知道点到了哪条柱（要用 `elementFromPoint`，不能靠 DOM 事件）。
 */
function onPointerDown(event: PointerEvent) {
  if (event.button === 0) {
    void pointerDown('left').catch((error: unknown) => console.error('[prismbar] 指针跟踪失败', error))
  } else if (event.button === 2) {
    void pointerDown('right').catch((error: unknown) => console.error('[prismbar] 指针跟踪失败', error))
  }
}
</script>

<template>
  <div
    class="rail"
    :class="[vertical ? 'is-vertical' : 'is-horizontal', `is-${edge}`, { 'is-offline': offline }]"
    :style="{ '--tick-width': String(tickWidth) }"
    @pointerdown="onPointerDown"
    @contextmenu.prevent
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
        <!-- 暂停断口：只在 paused 时显示（见样式里的理由） -->
        <div class="halt" />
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

/* 起点 / 终点刻度：低亮度实心块，跨满整条边条的厚度 */
.is-vertical .tick {
  flex: 0 0 calc(var(--tick-width) * var(--vpx));
  width: 100%;
  background: var(--tick-fill);
}

.is-horizontal .tick {
  flex: 0 0 calc(var(--tick-width) * var(--vpx));
  height: 100%;
  background: var(--tick-fill);
}

/* 柱与柱之间没有缝隙：多条柱拼成一条连续的色带（ADR-003 §2.4） */
.columns {
  display: flex;
  gap: 0;
  flex: 1 1 auto;
  min-width: 0;
  min-height: 0;
}

/*
 * 列表顺序 = 由屏幕内侧向屏幕边缘。
 * 所以第一条柱永远在内侧，最后一条（兜底柱）永远贴着物理边缘；
 * 左右/上下两个方向要反过来排，否则同一个"最底"会落到不同位置（ADR-003 §2.4）。
 */
.is-right .columns {
  flex-direction: row;
}

.is-left .columns {
  flex-direction: row-reverse;
}

.is-bottom .columns {
  flex-direction: column;
}

.is-top .columns {
  flex-direction: column-reverse;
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

/*
 * 最后一条恒为兜底柱（ADR-003 §2.4 / §2.4.2），它吸掉厚度换算的零头。
 *
 * 窗口厚度是 Rust 用 `round(Σ柱宽 × uiScale × dpr)` 算的，CSS 这边是 `Σ柱宽 × --vpx`：
 * 只要两侧的 `uiScale` 是同一个，差就只剩取整那不到 1 px。这不到 1 px 若落在最后一条柱
 * **之外**，就是一条透明缝——刻度是 `height/width: 100%`，量的是窗口而不是柱，于是看着
 * 像"起止刻度比兜底柱更长"。让它长在兜底柱上，失配最多表现为兜底柱胖一点。
 * 方向不用分支：四条边上"主轴末端"永远是屏幕边缘那一侧（§2.4 顺序）。
 */
.column:last-child {
  flex-grow: 1;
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

/*
 * 暂停：降饱和 + 断口（GLOSSARY §3「暂停」）。
 *
 * 3 vpx 的厚度画不出虚线边框，但沿**长度方向**打横断口是画得出来的：每 4 vpx 一段
 * 实色、4 vpx 一段空。断口是这个状态的形状语言，光靠"暗一点"不够——橙与灰在
 * 3 vpx 宽的一根细线上，亮度差远比色相差显眼，用户读不出"停住了"。
 *
 * 断口用 `height` 而不是 `transform: scaleY`：填充块的 scaleY 会把图案一起拉伸
 * （fill 10% 时每个断口变成 40 vpx），而暂停期间进度是冻结的，这一次布局只发生一次，
 * 不违反"只动 transform"（那条约束针对每秒变化的运行态，ADR-001 §3 R3）。
 */
.halt {
  display: none;
}

.column[data-tone='paused'] .fill {
  background: transparent;
}

.column[data-tone='paused'] .halt {
  display: block;
  position: absolute;
  left: 0;
  right: 0;
  bottom: 0;
  height: calc(var(--fill) * 100%);
  background: repeating-linear-gradient(
    to top,
    var(--phase-paused) 0 calc(4 * var(--vpx)),
    transparent calc(4 * var(--vpx)) calc(8 * var(--vpx))
  );
}

.is-horizontal .column[data-tone='paused'] .halt {
  right: auto;
  top: 0;
  bottom: 0;
  left: 0;
  width: calc(var(--fill) * 100%);
  height: 100%;
  background: repeating-linear-gradient(
    to right,
    var(--phase-paused) 0 calc(4 * var(--vpx)),
    transparent calc(4 * var(--vpx)) calc(8 * var(--vpx))
  );
}

.column[data-tone='idle'] .fill {
  background: var(--phase-idle);
}

/* 计时柱：独立色相，理由见 tokens.css 里 --tone-deadline 的注释（ADR-013 §3） */
.column[data-tone='deadline'] .fill {
  background: var(--tone-deadline);
}

/* 计时超限：满格并转红。只有它会在柱体上"变红"——离线态刻意用灰，见文件末尾 */
.column[data-tone='overdue'] .fill {
  background: var(--tone-overdue);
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

/*
 * IPC 断开（ADR-003 §2.2）：整条柱退成「未开始」的灰，**不画红框**。
 *
 * 柱只有 2–6 vpx 宽，1 vpx 的内描边在这里不是"框"，是把整条柱涂红——边界根本看不出来，
 * 只剩一块刺眼的红。灰是这套柱体里已有的语言（`--phase-idle`），它说的正是
 * "这条柱没有在走"，和起止刻度、兜底柱放在一起也不打架。
 *
 * 选择器写到 `.column .fill` 这一层，是为了压过下面的 `[data-tone]` 系列（0,4,0 > 0,3,0），
 * 所以它放在文件末尾，读的人一眼知道"离线态盖住所有色调"。
 */
.rail.is-offline .column .fill {
  background: var(--phase-idle);
}

/* 断口在说"暂停"；连状态都读不到时，它不该被当成一个状态 */
.rail.is-offline .column .halt {
  display: none;
}
</style>
