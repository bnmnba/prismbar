<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref } from 'vue'
import { listen } from '@tauri-apps/api/event'
import type { UnlistenFn } from '@tauri-apps/api/event'
import { TOOLS } from '../../modules/host/toolCatalog'
import { SHOT_FAILED, getShotHotkey, openTool } from '../../services/toolService'
import type { HotkeyState } from '../../services/toolService'
import { RECORD_REGION, beginOverlay } from '../../services/overlayService'
import type { RecordRegion } from '../../services/overlayService'
import { SHOT_PINNED } from '../../services/pinService'
import type { Pinned } from '../../services/pinService'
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

/** 快捷键那一行：未设置 / 被占用都照实说；组合本身在「我的 → 应用设置」里改。 */
const hotkeyText = computed(() => {
  const state = hotkey.value
  if (state === null) return '正在读快捷键…'
  if (state.label === null) return '截屏快捷键未设置；可在「我的 → 应用设置」里改。'
  return state.registered
    ? `框选截屏：${state.label}（不用先开面板）`
    : `框选截屏：${state.label} 被别的程序占着，按不响`
})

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
    failure.value = `打不开：${String(error)}`
  } finally {
    busy.value = false
  }
}

onMounted(async () => {
  // 面板只是隐藏、不销毁，所以这些监听会一直在：抓完屏面板自己回来，回执已经在等
  unlisteners.push(
    await listen<string>(SHOT_FAILED, (event) => {
      note.value = null
      failure.value = `截屏失败：${event.payload}`
    }),
    // 框选的结果不是"存了没存"，而是"屏上多了一张图"——复制与保存是那张图上的按钮
    await listen<Pinned>(SHOT_PINNED, (event) => {
      const { width, height } = event.payload
      failure.value = null
      note.value = `已贴到屏上：${width} × ${height}。鼠标移上去可以复制、保存或关掉。`
    }),
    await listen<RecordRegion>(RECORD_REGION, (event) => {
      const { width, height } = event.payload
      failure.value = null
      note.value = `已框出 ${width} × ${height} 的区域；录制本体还没做，这次只拿到选区。`
    }),
  )

  try {
    hotkey.value = await getShotHotkey()
  } catch (error) {
    console.error('[prismbar] 读取截屏快捷键失败', error)
  }
})

onUnmounted(() => {
  for (const unlisten of unlisteners) unlisten()
})
</script>

<template>
  <!-- 卡片区：三列方块。工具多了就往下排，整页随 `.body` 滚动 -->
  <div class="tiles">
    <button
      v-for="tool in TOOLS"
      :key="tool.id"
      class="tile"
      type="button"
      :disabled="!tool.ready || busy"
      @click="open(tool)"
    >
      <span class="tile-name">{{ tool.name }}</span>
      <span class="tile-summary">{{ tool.summary }}</span>
      <!-- 能开的标 ↗（会在别处出现），不能开的写「待做」——两种状态用字说，不靠颜色 -->
      <span class="tile-mark">{{ tool.ready ? '↗' : '待做' }}</span>
    </button>
  </div>

  <p v-if="failure" class="pg-note is-error">{{ failure }}</p>
  <p v-if="note !== null" class="pg-note">{{ note }}</p>
  <p class="pg-note">{{ hotkeyText }}</p>
  <p class="pg-note">
    取色有自己的窗口；截屏与录屏点开就直接在屏上框选。工具不占柱、不打扰计时。
  </p>
</template>

<style scoped>
.tiles {
  display: grid;
  grid-template-columns: repeat(3, 1fr);
  gap: calc(6 * var(--vpx));
}

/*
 * 方块卡片：直角、1 px 细线，内容从左上角排、↗ 贴右下角。
 * 不用圆角也不用填充色——一页里九张彩色方块会把面板本身的层级压平。
 */
.tile {
  position: relative;
  display: flex;
  flex-direction: column;
  gap: calc(4 * var(--vpx));
  aspect-ratio: 1;
  padding: calc(8 * var(--vpx));
  border: 1px solid var(--panel-line);
  background: transparent;
  color: var(--panel-fg);
  font: inherit;
  text-align: left;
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
  font-size: var(--font-title);
  font-weight: 600;
}

.tile:disabled .tile-name {
  color: var(--panel-fg-dim);
}

/* 说明只回答"这个工具干什么"，读一遍就够：注解档 */
.tile-summary {
  color: var(--panel-fg-dim);
  font-size: var(--font-meta);
  line-height: 1.5;
}

/* ↗ / 待做 贴右下角：卡片的空白留在中间，不再另造一个装饰 */
.tile-mark {
  margin-top: auto;
  align-self: flex-end;
  color: var(--panel-fg-dim);
  font-size: var(--font-meta);
}
</style>
