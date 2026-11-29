<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref } from 'vue'
import { listen } from '@tauri-apps/api/event'
import type { UnlistenFn } from '@tauri-apps/api/event'
import {
  OVERLAY_CLOSED,
  OVERLAY_OPENED,
  OVERLAY_RECT,
  cancelOverlay,
  confirmOverlay,
  getOverlayState,
  overlayPointer,
} from '../services/overlayService'
import type { OverlayMode, OverlayRect } from '../services/overlayService'
import { t } from '../i18n'

/**
 * 覆盖层（ADR-017）。一个窗口铺满虚拟屏，三种用途：
 *
 * ```text
 * pick    完全透明，只换光标      —— 不画像素，BitBlt 抓到的就是桌面原色
 * shot    压暗 + 选区挖洞 + 尺寸    —— 确认后由 Rust 从露面之前抓好的那一帧里裁
 * record  同 shot，提示不同        —— 只交矩形
 * ```
 *
 * **遮屏不在这里**（2026-11-28 修订）：它每块屏一个 `mask-N` 窗口，见 `MaskView.vue`。
 * 选区要能跨屏拖动，跨窗口拖不了，所以取色与框选仍然共用这一个铺虚拟屏的窗口。
 *
 * **这一页不算坐标**：选区的大小位置全来自 `overlay:rect`，Rust 用 `GetCursorPos`
 * 取点、换算成相对窗口的 CSS 像素再发过来。DOM 只负责"什么时候按下了"。
 */
const mode = ref<OverlayMode | null>(null)
const rect = ref<OverlayRect | null>(null)
const unlisteners: UnlistenFn[] = []

const selecting = computed(() => mode.value === 'shot' || mode.value === 'record')

const holeStyle = computed(() => {
  const current = rect.value
  if (current === null) return undefined
  return {
    left: `${current.x}px`,
    top: `${current.y}px`,
    width: `${current.width}px`,
    height: `${current.height}px`,
  }
})

const sizeText = computed(() => {
  const current = rect.value
  if (current === null) return ''
  return `${Math.round(current.width)} × ${Math.round(current.height)}`
})

const hintText = computed(() => {
  if (!selecting.value) return ''
  // 两句话一对：还没画出选区时是"怎么画"，画完之后是"怎么确认"
  const area = mode.value === 'record' ? 'record' : 'shot'
  return rect.value === null
    ? t(`overlay.${area}.drag`)
    : t(`overlay.${area}.confirm`)
})

/**
 * 按下。**不清掉已经画出来的选区**，也不自己数"双击"：
 *
 * 第一版在这里清空 `rect` 并重置起点、再靠 400 ms 计时判双击——结果是双击的两下
 * 各自清一次，Rust 那边两个 0 面积的选区，`confirm` 永远拿不到矩形（实机上就是
 * "能框、按了没反应"）。现在确认交给真正的 `dblclick` 事件，Rust 则记住上一次
 * 非空选区（ADR-017 §4.2）：第二下把两个角压成同一点也不影响确认。
 *
 * 新的一次拖动仍然从这一下算起，只是画面上那块旧选区要等到第一份
 * `overlay:rect` 到达才被换掉——少了中间那一帧空白。
 */
function onDown(event: PointerEvent) {
  if (!selecting.value && mode.value !== 'pick') return

  // 右键取消：与 Esc 同义（ADR-017 §4.1）
  if (event.button === 2) {
    void cancel()
    return
  }
  if (event.button !== 0) return

  void overlayPointer('down')
}

function onMove() {
  if (mode.value === null) return
  void overlayPointer('move')
}

function onUp() {
  if (mode.value === null) return
  void overlayPointer('up')
}

async function confirm() {
  if (!selecting.value) return
  try {
    await confirmOverlay()
  } catch (error) {
    console.error('[prismbar] 确认选区失败', error)
  }
}

async function cancel() {
  if (mode.value === null) return

  try {
    await cancelOverlay()
  } catch (error) {
    console.error('[prismbar] 取消覆盖层失败', error)
  }
}

function onKeydown(event: KeyboardEvent) {
  if (event.key === 'Escape') {
    event.preventDefault()
    void cancel()
    return
  }
  if (event.key === 'Enter' && selecting.value) {
    event.preventDefault()
    void confirm()
  }
}

onMounted(async () => {
  // 首次打开时窗口是现建的，`overlay:opened` 早于本页加载完——主动取一次当前模式
  try {
    mode.value = await getOverlayState()
  } catch (error) {
    console.error('[prismbar] 读取覆盖层状态失败', error)
  }

  unlisteners.push(
    await listen<{ mode: OverlayMode }>(OVERLAY_OPENED, (event) => {
      mode.value = event.payload.mode
      rect.value = null
    }),
    await listen<OverlayRect>(OVERLAY_RECT, (event) => {
      rect.value = event.payload
    }),
    await listen(OVERLAY_CLOSED, () => {
      mode.value = null
      rect.value = null
    }),
  )

  window.addEventListener('keydown', onKeydown)
})

onUnmounted(() => {
  for (const unlisten of unlisteners) unlisten()
  window.removeEventListener('keydown', onKeydown)
})
</script>

<template>
  <div
    class="overlay"
    :class="[mode === null ? 'is-idle' : `is-${mode}`]"
    @contextmenu.prevent
    @pointerdown="onDown"
    @pointermove="onMove"
    @pointerup="onUp"
    @dblclick="confirm"
  >
    <template v-if="selecting">
      <!-- 压暗 + 挖洞：一层 box-shadow 就够，既不截图也不拼四块（ADR-017 §4.2） -->
      <div v-if="rect === null" class="dim" />
      <div v-else class="hole" :style="holeStyle">
        <span class="size">{{ sizeText }}</span>
      </div>

      <p class="hint">{{ hintText }}</p>
    </template>
  </div>
</template>

<style scoped>
/*
 * 三种模式共用这一个根。**透明底色不给 pick 涂任何像素**：
 * 涂一层 rgba(0,0,0,.003) 虽然人眼看不出，但 BitBlt 抓到的每个像素都会暗 0.4%，
 * `#FFFFFF` 变成 `#FEFEFE`（ADR-017 §2.1）。
 */
.overlay {
  position: fixed;
  inset: 0;
  overflow: hidden;
  user-select: none;
  -webkit-user-select: none;
}

/*
 * 取色：吸管。用 32×32 PNG，不用 SVG——Chromium 不把 SVG 当光标解码，
 * `url()` 静默失败就退成后面的 `crosshair`（实机表现："点了取色，指针还是十字"）。
 * 热点 `1 1` = 尖端那个像素，必须和取样点重合（ADR-017 §4.1）。
 * `?no-inline`：默认会被内联成 base64，这里要一个真实文件地址——光标是系统去加载的，
 * 留一份能直接打开看的 PNG，出问题时好排查。
 */
.is-pick {
  cursor: url('../assets/cursor-pick.png?no-inline') 1 1, crosshair;
}

/* 框选：十字光标由这里给。系统光标形状归指针下的窗口，覆盖层就是那个窗口 */
.is-shot,
.is-record {
  cursor: crosshair;
}

.is-idle {
  /* 已经收起了（事件还没到），什么也不画、也不该挡住点击 */
  pointer-events: none;
}

/*
 * 还没拖出选区时整屏压暗。
 * 压暗层、挖洞、尺寸、提示都不吃指针：双击要落在根上才连得起来，
 * 也让 `dblclick` 不必去猜两次点击命中同一个子元素。
 */
.dim {
  position: fixed;
  inset: 0;
  background: rgba(0, 0, 0, 0.45);
  pointer-events: none;
}

/*
 * 选区：本身透明，靠 9999px 的 box-shadow 把**外面**压暗。
 * 比"四个矩形拼边框"简单得多，也不会在边界上留一条缝。
 */
.hole {
  position: absolute;
  box-shadow: 0 0 0 9999px rgba(0, 0, 0, 0.45);
  outline: 1px solid var(--phase-focus);
  outline-offset: 0;
  pointer-events: none;
}

/* 尺寸贴着选区右下角的外侧：不出框，也不盖住框里的内容 */
.size {
  position: absolute;
  top: 100%;
  left: 0;
  margin-top: calc(4 * var(--vpx));
  padding: 0 calc(4 * var(--vpx));
  background: rgba(0, 0, 0, 0.62);
  color: #f2f3f5;
  font-size: calc(11 * var(--vpx));
  font-variant-numeric: tabular-nums;
  white-space: nowrap;
  pointer-events: none;
}

/* 提示固定在顶部中间：选中区域在哪都不会被它盖住 */
.hint {
  position: fixed;
  top: calc(24 * var(--vpx));
  left: 50%;
  transform: translateX(-50%);
  margin: 0;
  padding: calc(4 * var(--vpx)) calc(10 * var(--vpx));
  background: rgba(0, 0, 0, 0.62);
  color: #f2f3f5;
  font-size: calc(12 * var(--vpx));
  white-space: nowrap;
  pointer-events: none;
}
</style>
