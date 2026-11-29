<script setup lang="ts">
import { getCurrentWindow } from '@tauri-apps/api/window'
import { closeTool } from '../../services/toolService'
import { t } from '../../i18n'

/**
 * 工具窗口的外框：标题栏 + ×。
 *
 * 与面板同一套观感（暗色、直角、1 px 细线、`100vh` 定高），但不复用面板组件——
 * 面板那一页的高度、页签、滚动容器都是"面板"的，工具窗口只要一个标题和一块内容区。
 */
defineProps<{ title: string }>()

/**
 * 拖动标题栏。**避开标题栏里的按钮**：`startDragging()` 在 Windows 上是同步的
 * `SendMessageW(WM_NCLBUTTONDOWN)`，会把这次点击的 `mouseup` 一起吃掉，
 * 于是按钮点了没反应（与面板同一条理由，见 `PanelView.dragPanel`）。
 */
function drag(event: PointerEvent) {
  if (event.button !== 0) return
  if ((event.target as HTMLElement | null)?.closest('button')) return
  void getCurrentWindow().startDragging()
}

/** 失败要能在控制台看见，否则「点了没反应」无从查起。 */
async function close() {
  try {
    await closeTool()
  } catch (error) {
    console.error('[prismbar] 收起工具窗口失败', error)
  }
}
</script>

<template>
  <div class="shell">
    <header class="title" @pointerdown="drag">
      <span class="name">{{ title }}</span>
      <!-- 按下时不冒泡到 header：否则 startDragging 会吃掉这次点击 -->
      <button
        class="close"
        type="button"
        :title="t('tool.close')"
        :aria-label="t('tool.close')"
        @pointerdown.stop
        @click="close"
      >
        ×
      </button>
    </header>

    <section class="body">
      <slot />
    </section>
  </div>
</template>

<style scoped>
.shell {
  display: flex;
  flex-direction: column;
  /* 窗口本身就是视口；`height: 100%` 在这条链上会退化成 auto，露出桌面（同 PanelView） */
  box-sizing: border-box;
  height: 100vh;
  overflow: hidden;
  background: var(--panel-bg);
  color: var(--panel-fg);
  border: 1px solid var(--panel-line);
  font-size: var(--font-body);
  line-height: 1.5;
}

.title {
  display: flex;
  align-items: center;
  justify-content: space-between;
  flex: 0 0 auto;
  padding: calc(6 * var(--vpx)) calc(8 * var(--vpx));
  border-bottom: 1px solid var(--panel-line);
  cursor: move;
}

.name {
  letter-spacing: calc(1 * var(--vpx));
  color: var(--panel-fg-dim);
}

.close {
  width: calc(18 * var(--vpx));
  height: calc(18 * var(--vpx));
  padding: 0;
  border: 0;
  background: transparent;
  color: var(--panel-fg-dim);
  font-size: calc(14 * var(--vpx));
  line-height: 1;
  cursor: pointer;
}

.close:hover {
  background: var(--panel-hover);
  color: var(--panel-fg);
}

.body {
  flex: 1 1 auto;
  padding: calc(10 * var(--vpx)) calc(12 * var(--vpx)) calc(14 * var(--vpx));
  overflow-y: auto;
}

/* 直角细线滚动条：槽 10 vpx、线 2 vpx、四周留白 4 vpx（与面板同一口径） */
.body::-webkit-scrollbar {
  width: var(--scrollbar-gutter);
  height: var(--scrollbar-gutter);
}

.body::-webkit-scrollbar-track,
.body::-webkit-scrollbar-corner {
  background: transparent;
}

.body::-webkit-scrollbar-button {
  display: none;
  width: 0;
  height: 0;
}

.body::-webkit-scrollbar-thumb {
  border: var(--scrollbar-inset) solid transparent;
  background-color: var(--scrollbar-thumb);
  background-clip: content-box;
}

.body::-webkit-scrollbar-thumb:hover {
  background-color: var(--scrollbar-thumb-hover);
}
</style>
