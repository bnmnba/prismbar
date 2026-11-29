<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref } from 'vue'
import { listen } from '@tauri-apps/api/event'
import type { UnlistenFn } from '@tauri-apps/api/event'
import { TOOLS, toolName, toolSummary } from '../../modules/host/toolCatalog'
import { SHOT_FAILED, getShotHotkey, openTool } from '../../services/toolService'
import { APP_LANGUAGE_CHANGED } from '../../services/systemService'
import type { HotkeyState } from '../../services/toolService'
import { RECORD_REGION, beginOverlay } from '../../services/overlayService'
import type { RecordRegion } from '../../services/overlayService'
import { SHOT_PINNED } from '../../services/pinService'
import type { Pinned } from '../../services/pinService'
import { t } from '../../i18n'
import '../../styles/panel-page.css'

/**
 * 工具箱页（ADR-015 §2）。
 *
 * 一张方块卡片 = 一个工具。**不是每个工具都开窗口**：取色要能盖在别的程序上看颜色，
 * 所以有自己的窗口；截屏与录屏要的只是"一个选区"，点卡片直接在屏上框选（ADR-015 §4）。
 * 这一页同时也是它们的回执：截完、框完，那句话写在这里。
 */
const failure = ref<string | null>(null)
const busy = ref(false)
/** 做完之后的那句话：框出多大的录屏区域，或者截到了多大一张。 */
const note = ref<string | null>(null)
const hotkey = ref<HotkeyState | null>(null)
const unlisteners: UnlistenFn[] = []

/**
 * 读一次快捷键。**换语言之后要重读**：键名里带语言（`Ctrl+Num1` ↔ `Ctrl+数字键盘1`），
 * 那是 Rust 在命令出口按当时语言拼好的字符串，前端换字换不到它。
 */
async function refreshHotkey() {
  try {
    hotkey.value = await getShotHotkey()
  } catch (error) {
    console.error('[prismbar] 读取截屏快捷键失败', error)
  }
}

/** 快捷键那一行：未设置 / 被占用都照实说；组合本身在「我的 → 应用设置」里改。 */
const hotkeyText = computed(() => {
  const state = hotkey.value
  if (state === null) return t('tools.hotkey.loading')
  if (state.label === null) return t('tools.hotkey.unset')
  return t(state.registered ? 'tools.hotkey.on' : 'tools.hotkey.occupied', {
    label: state.label,
  })
})

/**
 * 悬浮说明：一句话讲清这个工具做什么。**说明不进卡片**（卡片只留名字），
 * 鼠标停在上面才出来——工具箱是"看一眼就知道点哪个"的地方，说明是备查的。
 *
 * 还不能用的工具在后面缀上「待做」：状态要用字说，不能只靠灰。
 */
function tip(tool: (typeof TOOLS)[number]): string {
  return tool.ready ? toolSummary(tool) : `${toolSummary(tool)} · ${t('tools.notReady')}`
}

/**
 * 开一个工具。两种形态由目录里那条声明决定，这里不按 id 写分支：
 * 有 `overlay` 的直接开覆盖层的某个模式，其余的开自己的窗口。
 */
async function open(tool: (typeof TOOLS)[number]) {
  if (busy.value) return

  busy.value = true
  failure.value = null
  note.value = null

  try {
    if (tool.overlay !== undefined) await beginOverlay(tool.overlay)
    else await openTool(tool.id)
  } catch (error) {
    console.error('[prismbar] 打开工具失败', error)
    failure.value = t('tools.openFailed', { reason: String(error) })
  } finally {
    busy.value = false
  }
}

onMounted(async () => {
  // 面板只是隐藏、不销毁，所以这些监听会一直在：抓完屏面板自己回来，回执已经在等
  unlisteners.push(
    await listen<string>(SHOT_FAILED, (event) => {
      note.value = null
      failure.value = t('tools.shotFailed', { reason: event.payload })
    }),
    // 框选的结果不是"存了没存"，而是"屏上多了一张图"——复制与保存是那张图上的按钮
    await listen<Pinned>(SHOT_PINNED, (event) => {
      const { width, height } = event.payload
      failure.value = null
      note.value = t('tools.pinned', { w: width, h: height })
    }),
    await listen(APP_LANGUAGE_CHANGED, () => {
      void refreshHotkey()
    }),
    await listen<RecordRegion>(RECORD_REGION, (event) => {
      const { width, height } = event.payload
      failure.value = null
      note.value = t('tools.recordRegion', { w: width, h: height })
    }),
  )

  await refreshHotkey()
})

onUnmounted(() => {
  for (const unlisten of unlisteners) unlisten()
})
</script>

<template>
  <!-- 卡片区：三列，一张卡片只有名字。工具多了就往下排，整页随 `.body` 滚动 -->
  <div class="tiles">
    <button
      v-for="tool in TOOLS"
      :key="tool.id"
      class="tile"
      type="button"
      :title="tip(tool)"
      :disabled="!tool.ready || busy"
      @click="open(tool)"
    >
      <span class="tile-name">{{ toolName(tool) }}</span>
      <!-- 还不能用的后面缀「待做」：状态用字说，不能只靠灰 -->
      <span v-if="!tool.ready" class="tile-mark">{{ t('tools.notReady') }}</span>
    </button>
  </div>

  <p v-if="failure" class="pg-note is-error">{{ failure }}</p>
  <p v-if="note !== null" class="pg-note">{{ note }}</p>
  <p class="pg-note">{{ hotkeyText }}</p>
  <p class="pg-note">{{ t('tools.footer') }}</p>
</template>

<style scoped>
/*
 * `minmax(0, 1fr)` 而不是 `1fr`：后者等于 `minmax(auto, 1fr)`，列宽会被卡片内容的
 * **最小内容宽度**顶开。英文的 `Screen recording` 比中文的「录屏」宽一倍多，
 * 三列各顶一点就宽出面板，整页冒出横向滚动条（2026-11-29 实测）。
 */
.tiles {
  display: grid;
  grid-template-columns: repeat(3, minmax(0, 1fr));
  gap: calc(6 * var(--vpx));
}

/*
 * 一张卡片只有名字（2026-11-29 改）：说明挪进 `title`，鼠标悬浮才出来。
 *
 * 原先卡片是一张"方块"：名字 + 说明 + 右下角 ↗，`aspect-ratio: 1` 定形。
 * 问题有两个——说明一长卡片就跟着长（英文比中文高一半），而方块本身在只有
 * 三个工具的一页里也显得太大。现在高度只由一行字决定，卡片回到"按钮"的体量。
 * 直角、1 px 细线、无填充：这套界面只有细线，没有阴影与色块。
 */
.tile {
  display: flex;
  align-items: center;
  justify-content: center;
  gap: calc(4 * var(--vpx));
  min-width: 0;
  min-height: calc(30 * var(--vpx));
  padding: calc(6 * var(--vpx)) calc(8 * var(--vpx));
  border: 1px solid var(--panel-line);
  background: transparent;
  color: var(--panel-fg);
  font: inherit;
  text-align: center;
  cursor: pointer;
}

.tile:hover:not(:disabled) {
  border-color: var(--panel-fg-dim);
  background: var(--panel-hover);
}

.tile:disabled {
  color: var(--panel-fg-dim);
  cursor: default;
}

.tile-name {
  font-weight: 600;
  /* 长单词断行而不是撑破列宽；`anywhere` 连最小内容宽度一起算进去 */
  overflow-wrap: anywhere;
}

/* 只有还不能用的工具才出现：一行名字里缀一个「待做」，不另起一行 */
.tile-mark {
  color: var(--panel-fg-dim);
  font-size: var(--font-meta);
}
</style>
