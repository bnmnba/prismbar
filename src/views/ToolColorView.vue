<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref } from 'vue'
import { listen } from '@tauri-apps/api/event'
import type { UnlistenFn } from '@tauri-apps/api/event'
import ToolShell from '../components/tool/ToolShell.vue'
import { FAMOUS_COLORS } from '../data/famousColors'
import type { FamousColor } from '../data/famousColors'
import { COLOR_PICKED, PICK_CANCELLED, copyHex } from '../services/toolService'
import type { PickedColor } from '../services/toolService'
import { beginOverlay } from '../services/overlayService'
import { applyScale, getMetrics, panelScale } from '../services/uiService'
import '../styles/panel-page.css'

/**
 * 取色窗口（ADR-015 §3）。
 *
 * 一页两件事：**当前颜色**（读数值 + 出处）与**世界名色**（点一下即选中并复制）。
 *
 * 吸管走覆盖层的 `pick` 模式：那层**完全透明**，窗口不必藏起来，也不截图——
 * 屏幕上看到的还是活的画面，左键按下的那一刻读一个像素（ADR-017 §4.1）。
 */
interface CurrentColor {
  hex: string
  name: string
  /** 出处；吸管取到的颜色没有出处 */
  note: string | null
  /** 出自哪一组；吸管取到的没有组 */
  source: string | null
}

const current = ref<CurrentColor | null>(null)
const feed = ref('点色块选中并复制 HEX；吸管可以取屏幕上任意一处。')
const failed = ref(false)
const picking = ref(false)
const unlisteners: UnlistenFn[] = []

const rgbText = computed(() => {
  const color = current.value
  if (color === null) return '—'

  const value = color.hex.slice(1)
  const r = parseInt(value.slice(0, 2), 16)
  const g = parseInt(value.slice(2, 4), 16)
  const b = parseInt(value.slice(4, 6), 16)
  return `rgb(${r}, ${g}, ${b})`
})

/** 一行反馈：复制结果、取消、失败都写在同一处，切换时页面不跳。 */
function say(text: string, error = false) {
  feed.value = text
  failed.value = error
}

async function copy(value: string, done: string) {
  try {
    await copyHex(value)
    say(done)
  } catch (error) {
    console.error('[prismbar] 复制颜色失败', error)
    say(`复制失败：${String(error)}`, true)
  }
}

/** 点色块 = 选中 + 复制。少一步，也让"能不能直接拿去用"有明确答案。 */
async function choose(color: FamousColor, source: string) {
  const hex = color.hex.toUpperCase()
  current.value = { hex, name: color.name, note: color.note, source }
  await copy(hex, `已复制 ${hex} · ${color.name}`)
}

async function pipette() {
  if (picking.value) return

  picking.value = true
  say('移到目标位置后左键取色，右键或 Esc 取消。')

  try {
    await beginOverlay('pick')
  } catch (error) {
    picking.value = false
    console.error('[prismbar] 开始取色失败', error)
    say(`取色没能开始：${String(error)}`, true)
  }
}

async function copyCurrent() {
  const color = current.value
  if (color === null) return
  await copy(color.hex, `已复制 ${color.hex}`)
}

onMounted(async () => {
  try {
    const metrics = await getMetrics()
    applyScale(panelScale(metrics.scale))
  } catch (error) {
    console.error('[prismbar] 读取界面度量失败', error)
  }

  unlisteners.push(
    await listen<PickedColor>(COLOR_PICKED, (event) => {
      picking.value = false
      const hex = event.payload.hex.toUpperCase()
      current.value = { hex, name: '屏幕取色', note: null, source: null }
      void copy(hex, `已取到 ${hex}，已复制`)
    }),
    await listen<string | null>(PICK_CANCELLED, (event) => {
      picking.value = false
      const reason = event.payload
      // 载荷 `null` = 用户自己取消；有文字 = 没取成，把原因照实写出来
      if (reason === null) say('已取消取色，什么也没改。')
      else say(reason, true)
    }),
  )
})

onUnmounted(() => {
  for (const unlisten of unlisteners) unlisten()
})
</script>

<template>
  <ToolShell title="取色">
    <div class="now">
      <div
        class="chip"
        :class="{ 'is-empty': current === null }"
        :style="current === null ? undefined : { background: current.hex }"
      />
      <div class="meta">
        <span class="hex">{{ current?.hex ?? '—' }}</span>
        <span class="dim">{{ rgbText }}</span>
        <span v-if="current" class="dim">
          {{ current.name }}{{ current.source === null ? '' : ` · ${current.source}` }}
        </span>
      </div>
    </div>

    <p v-if="current?.note" class="pg-note">{{ current.note }}</p>

    <div class="actions">
      <button class="pg-btn" type="button" :disabled="picking" @click="pipette">
        {{ picking ? '取色中…' : '吸管取色' }}
      </button>
      <button class="pg-btn is-ghost" type="button" :disabled="current === null" @click="copyCurrent">
        复制 HEX
      </button>
    </div>

    <p class="pg-note" :class="{ 'is-error': failed }">{{ feed }}</p>

    <section v-for="group in FAMOUS_COLORS" :key="group.title" class="group">
      <h3 class="group-title">{{ group.title }}</h3>
      <div class="swatches">
        <button
          v-for="color in group.colors"
          :key="color.en"
          class="swatch"
          type="button"
          :class="{ 'is-on': current?.hex === color.hex.toUpperCase() }"
          :title="`${color.hex} · ${color.en}`"
          @click="choose(color, group.title)"
        >
          <span class="swatch-color" :style="{ background: color.hex }" />
          <span class="swatch-name">{{ color.name }}</span>
        </button>
      </div>
    </section>

    <p class="pg-note">
      色值都是 sRGB：屏幕上取到的也是系统合成后的 sRGB 值，HDR 与广色域屏会有偏差。
    </p>
  </ToolShell>
</template>

<style scoped>
.now {
  display: flex;
  align-items: stretch;
  gap: calc(10 * var(--vpx));
}

/* 颜色块：直角、无描边（描边会把颜色值挤偏一像素的观感） */
.chip {
  flex: 0 0 auto;
  width: calc(88 * var(--vpx));
  height: calc(88 * var(--vpx));
}

/* 还没选颜色：只留一个空框，不用灰色冒充一个"颜色" */
.chip.is-empty {
  border: 1px solid var(--panel-line);
}

.meta {
  display: flex;
  flex-direction: column;
  justify-content: center;
  gap: calc(3 * var(--vpx));
  min-width: 0;
}

.hex {
  font-size: var(--font-num);
  font-variant-numeric: tabular-nums;
  line-height: 1.2;
}

.dim {
  color: var(--panel-fg-dim);
  font-size: var(--font-meta);
}

.actions {
  display: flex;
  gap: calc(6 * var(--vpx));
  margin-top: calc(10 * var(--vpx));
}

.group {
  margin-top: calc(12 * var(--vpx));
}

.group-title {
  margin: 0 0 calc(6 * var(--vpx));
  color: var(--panel-fg-dim);
  font-size: var(--font-meta);
  font-weight: 400;
}

/* 四列：320 vpx 的窗口里，色块 44 + 名字 4 个字都放得下 */
.swatches {
  display: grid;
  grid-template-columns: repeat(4, 1fr);
  gap: calc(6 * var(--vpx));
}

.swatch {
  display: flex;
  flex-direction: column;
  gap: calc(4 * var(--vpx));
  padding: 0;
  border: 1px solid transparent;
  background: transparent;
  color: var(--panel-fg-dim);
  font: inherit;
  text-align: left;
  cursor: pointer;
}

.swatch:hover {
  color: var(--panel-fg);
  border-color: var(--panel-line);
}

/* 选中的那一个：整块描边，不靠亮度（色块本身的亮度由颜色决定，不可控） */
.swatch.is-on {
  color: var(--panel-fg);
  border-color: var(--panel-fg);
}

.swatch-color {
  display: block;
  width: 100%;
  height: calc(26 * var(--vpx));
}

.swatch-name {
  display: block;
  padding: 0 calc(2 * var(--vpx));
  font-size: var(--font-meta);
  line-height: 1.3;
  overflow-wrap: anywhere;
}
</style>
