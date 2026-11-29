<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref } from 'vue'
import { listen } from '@tauri-apps/api/event'
import type { UnlistenFn } from '@tauri-apps/api/event'
import ToolShell from '../components/tool/ToolShell.vue'
import { FAMOUS_COLORS, colorName, colorNote, groupTitle } from '../data/famousColors'
import type { ColorGroup, FamousColor } from '../data/famousColors'
import { COLOR_PICKED, PICK_CANCELLED, copyHex } from '../services/toolService'
import type { PickedColor } from '../services/toolService'
import { beginOverlay } from '../services/overlayService'
import { applyScale, getMetrics, panelScale } from '../services/uiService'
import { t } from '../i18n'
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
  /** 点色块选中的那条世界名色；吸管取到的颜色没有它，也就没有出处 */
  color: FamousColor | null
  /** 出自哪一组；吸管取到的没有组 */
  group: ColorGroup | null
}

const current = ref<CurrentColor | null>(null)
/**
 * 那一行反馈。`null` = 还没做过任何事，显示引导语。
 *
 * 引导语**不预先算成字符串**：那样切语言之后它还停在旧的那句。做过的事（复制了什么、
 * 为什么没取成）是当时的事实，按当时语言记下来，不重译。
 */
const feed = ref<string | null>(null)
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
    say(t('color.copyFailed', { reason: String(error) }), true)
  }
}

/** 点色块 = 选中 + 复制。少一步，也让"能不能直接拿去用"有明确答案。 */
async function choose(color: FamousColor, group: ColorGroup) {
  const hex = color.hex.toUpperCase()
  current.value = { hex, color, group }
  await copy(hex, t('color.copiedNamed', { hex, name: colorName(color) }))
}

async function pipette() {
  if (picking.value) return

  picking.value = true
  say(t('color.pickingHint'))

  try {
    await beginOverlay('pick')
  } catch (error) {
    picking.value = false
    console.error('[prismbar] 开始取色失败', error)
    say(t('color.pickFailed', { reason: String(error) }), true)
  }
}

async function copyCurrent() {
  const color = current.value
  if (color === null) return
  await copy(color.hex, t('color.copied', { hex: color.hex }))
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
      current.value = { hex, color: null, group: null }
      void copy(hex, t('color.picked', { hex }))
    }),
    await listen<string | null>(PICK_CANCELLED, (event) => {
      picking.value = false
      const reason = event.payload
      // 载荷 `null` = 用户自己取消；有文字 = 没取成，把原因照实写出来
      if (reason === null) say(t('color.cancelled'))
      else say(reason, true)
    }),
  )
})

onUnmounted(() => {
  for (const unlisten of unlisteners) unlisten()
})
</script>

<template>
  <ToolShell :title="t('color.title')">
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
          {{
            (current.color === null ? t('color.pickedFromScreen') : colorName(current.color)) +
            (current.group === null ? '' : ` · ${groupTitle(current.group)}`)
          }}
        </span>
      </div>
    </div>

    <p v-if="current?.color" class="pg-note">{{ colorNote(current.color) }}</p>

    <div class="actions">
      <button class="pg-btn" type="button" :disabled="picking" @click="pipette">
        {{ picking ? t('color.picking') : t('color.pipette') }}
      </button>
      <button class="pg-btn is-ghost" type="button" :disabled="current === null" @click="copyCurrent">
        {{ t('color.copyHex') }}
      </button>
    </div>

    <p class="pg-note" :class="{ 'is-error': failed }">{{ feed ?? t('color.feedInitial') }}</p>

    <section v-for="group in FAMOUS_COLORS" :key="group.title" class="group">
      <h3 class="group-title">{{ groupTitle(group) }}</h3>
      <div class="swatches">
        <button
          v-for="color in group.colors"
          :key="color.en"
          class="swatch"
          type="button"
          :class="{ 'is-on': current?.hex === color.hex.toUpperCase() }"
          :title="`${color.hex} · ${color.en}`"
          @click="choose(color, group)"
        >
          <span class="swatch-color" :style="{ background: color.hex }" />
          <span class="swatch-name">{{ colorName(color) }}</span>
        </button>
      </div>
    </section>

    <p class="pg-note">{{ t('color.footer') }}</p>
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
