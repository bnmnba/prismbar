<script setup lang="ts">
import { onMounted, ref } from 'vue'
import { getCurrentWindow } from '@tauri-apps/api/window'
import BarView from './views/BarView.vue'
import PanelView from './views/PanelView.vue'

/**
 * 同一个前端包伺候两个窗口：靠窗口 label 分流，不碰 URL。
 *
 * 用 label 而不是 `?view=panel`：生产构建下资源路径带 query 会让协议处理器找不到文件，
 * 而 label 在窗口创建时就定了，读它不经过任何 IPC。
 */
function currentLabel(): string {
  try {
    return getCurrentWindow().label
  } catch {
    // 在浏览器里直接开 dev server 时没有 Tauri 元数据，按柱窗口渲染
    return 'bar'
  }
}

const isPanel = ref(currentLabel() === 'panel')

onMounted(() => {
  isPanel.value = currentLabel() === 'panel'
})
</script>

<template>
  <PanelView v-if="isPanel" />
  <BarView v-else />
</template>
