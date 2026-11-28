<script setup lang="ts">
import { onMounted, ref } from 'vue'
import { getCurrentWindow } from '@tauri-apps/api/window'
import MaskView from './views/MaskView.vue'
import OverlayView from './views/OverlayView.vue'
import PanelView from './views/PanelView.vue'
import PinView from './views/PinView.vue'
import ToolColorView from './views/ToolColorView.vue'

/**
 * 同一个前端包伺候所有 WebView 窗口：面板、覆盖层（取色 / 框选）、遮屏（每屏一个）、
 * 工具窗口、贴图。靠窗口 label 分流，不碰 URL。
 *
 * 用 label 而不是 `?view=panel`：生产构建下资源路径带 query 会让协议处理器找不到文件，
 * 而 label 在窗口创建时就定了，读它不经过任何 IPC。
 *
 * **柱体没有页面**：它是原生窗口，由 Rust 的 `bar_window` 用 GDI 直接画（ADR-018）。
 * 所以这里没有它的分支，任何不认识的 label 就什么都不渲染。
 */
function currentLabel(): string {
  try {
    return getCurrentWindow().label
  } catch {
    // 在浏览器里直接开 dev server 时没有 Tauri 元数据：不认任何窗口，渲染空白
    return ''
  }
}

const label = ref(currentLabel())

onMounted(() => {
  label.value = currentLabel()
})
</script>

<template>
  <OverlayView v-if="label === 'overlay'" />
  <!-- 遮屏是每块屏一个 `mask-N`：一块屏一个窗口，各自铺满（ADR-017 §4.4 修订） -->
  <MaskView v-else-if="label.startsWith('mask-')" />
  <PanelView v-else-if="label === 'panel'" />
  <ToolColorView v-else-if="label === 'tool-color'" />
  <!-- 贴图窗口是 `pin-N`：一张图一个窗口，数量不固定，所以按前缀分流 -->
  <PinView v-else-if="label.startsWith('pin-')" />
</template>
