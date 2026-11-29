<script setup lang="ts">
import { nextTick, onMounted, onUnmounted, ref } from 'vue'
import { getCurrentWindow } from '@tauri-apps/api/window'
import {
  pinClose,
  pinCopy,
  pinImage,
  pinLayout,
  pinReady,
  pinSave,
} from '../services/pinService'
import type { PinSide } from '../services/pinService'
import { t } from '../i18n'

/**
 * 一张贴图（ADR-015 §4.1）。
 *
 * 窗口 = 标题栏 + 图：图是选区的物理像素、仍在选区原来的位置，所以它看起来是
 * "那块屏被冻在那儿了"。标题栏与图都能拖着走（`startDragging` 交给系统，不自己算位移）。
 *
 * 三个按钮在标题栏里、占满栏高，常驻可见——它现在就是一条标题栏，按钮藏起来只剩一条黑边。
 * 栏在图哪一侧由屏幕空间决定，所以要**先问 `pinLayout` 再报 `ready`**——窗口按正确的一侧
 * 排好之后才显示。
 *
 * 这一页按物理像素对齐（1 图像像素 = 1 物理像素），所以尺寸是裸 CSS px，不乘 vpx——
 * 与覆盖层同一类例外（ADR-011 §2.2 / ADR-017 §3）。
 */
const win = getCurrentWindow()
const label = win.label

const src = ref<string | null>(null)
const hint = ref<string | null>(null)
const busy = ref(false)

/** 标题栏在哪侧、多高：Rust 按显示器的可用空间判断，页面只负责照着排。 */
const side = ref<PinSide>('top')
const band = ref(24)

let hideAt: number | undefined

function say(text: string) {
  hint.value = text
  window.clearTimeout(hideAt)
  hideAt = window.setTimeout(() => {
    hint.value = null
  }, 1600)
}

onMounted(async () => {
  try {
    const bytes = await pinImage(label)
    src.value = URL.createObjectURL(new Blob([bytes], { type: 'image/bmp' }))
  } catch (error) {
    console.error('[prismbar] 贴图读不出来', error)
    say(t('pin.readFailed'))
  }

  // 先拿方向、再报 ready：窗口显示时页面已经按正确的一侧排好，
  // 否则第一帧会把按钮排在图上（正是这次要改掉的样子）。
  try {
    const layout = await pinLayout(label)
    side.value = layout.side
    band.value = layout.band
    await nextTick()
  } catch (error) {
    console.error('[prismbar] 读不到贴图排版', error)
  }

  // 画好再显示：先显示后画会闪一下空白（ADR-017 §4.2 同一条理由）。
  // 这时窗口可能已经被关掉（`pin_close` 先摘像素再销毁窗口），失败不算错。
  try {
    await pinReady(label)
  } catch (error) {
    console.error('[prismbar] 显示贴图失败', error)
  }

  window.addEventListener('keydown', onKeydown)
})

onUnmounted(() => {
  if (src.value !== null) URL.revokeObjectURL(src.value)
  window.clearTimeout(hideAt)
  window.removeEventListener('keydown', onKeydown)
})

/** 按住标题栏或整张图就拖窗口：位移由系统处理，不经过前端（也与混合 DPI 无关）。 */
function startDrag(event: PointerEvent) {
  if (event.button !== 0) return
  void win.startDragging().catch((error: unknown) => {
    console.error('[prismbar] 拖动贴图失败', error)
  })
}

/** Esc 关掉这张图。窗口不抢焦点，所以只有点过它之后键盘才到得了这里。 */
function onKeydown(event: KeyboardEvent) {
  if (event.key === 'Escape') void close()
}

async function copy() {
  if (busy.value) return
  busy.value = true
  try {
    await pinCopy(label)
    say(t('pin.copied'))
  } catch (error) {
    console.error('[prismbar] 复制贴图失败', error)
    say(t('pin.copyFailed', { reason: String(error) }))
  } finally {
    busy.value = false
  }
}

async function save() {
  if (busy.value) return
  busy.value = true
  try {
    await pinSave(label)
    say(t('pin.saved'))
  } catch (error) {
    console.error('[prismbar] 保存贴图失败', error)
    say(t('pin.saveFailed', { reason: String(error) }))
  } finally {
    busy.value = false
  }
}

async function close() {
  try {
    await pinClose(label)
  } catch (error) {
    console.error('[prismbar] 关闭贴图失败', error)
  }
}
</script>

<template>
  <div class="pin" :data-side="side" :style="{ '--band': `${band}px` }">
    <!-- 标题栏：深色一整条，按住就能拖。按钮停传播，否则一按就开始拖窗口 -->
    <div class="bar" @pointerdown="startDrag">
      <p v-if="hint !== null" class="hint">{{ hint }}</p>
      <div class="tools" @pointerdown.stop>
        <button class="tool" type="button" :title="t('pin.copy')" @click="copy">
          <svg viewBox="0 0 16 16" aria-hidden="true">
            <rect x="5.5" y="5.5" width="8" height="8" rx="1" />
            <path d="M10.5 5.5V3.6a1 1 0 0 0-1-1H3.6a1 1 0 0 0-1 1v5.9a1 1 0 0 0 1 1h1.9" />
          </svg>
        </button>
        <button class="tool" type="button" :title="t('pin.save')" @click="save">
          <svg viewBox="0 0 16 16" aria-hidden="true">
            <path d="M3 3h7.2L13 5.8V13H3z" />
            <path d="M5.6 3v3.4h4.4V3" />
            <path d="M5.6 13V9.4h4.8V13" />
          </svg>
        </button>
        <button class="tool" type="button" :title="t('pin.close')" @click="close">
          <svg viewBox="0 0 16 16" aria-hidden="true">
            <path d="M4.2 4.2l7.6 7.6M11.8 4.2l-7.6 7.6" />
          </svg>
        </button>
      </div>
    </div>

    <img v-if="src !== null" class="shot" :src="src" alt="" draggable="false" @pointerdown="startDrag" />
  </div>
</template>

<style scoped>
/*
 * 根 = 标题栏 + 图。窗口比图高一条栏，栏永远贴在"外侧"，图永远落在选区原位置。
 */
.pin {
  position: fixed;
  inset: 0;
  display: flex;
  flex-direction: column;
  overflow: hidden;
  cursor: default;
}

/* 栏在图下方时整列翻过来，DOM 顺序不用变 */
.pin[data-side='bottom'] {
  flex-direction: column-reverse;
}

/*
 * 1 px 框画在整个窗口上：一层 `inset: 0` 的覆盖层，不占内容像素。
 * 不能挂在 `<img>` 的 `inset` 阴影上——`<img>` 是替换元素，图的内容画在阴影之上，
 * 那道边根本看不见（实机反馈"截完没边框"就是这个）。
 */
.pin::after {
  content: '';
  position: absolute;
  inset: 0;
  box-shadow: inset 0 0 0 1px rgba(186, 194, 205, 0.95);
  pointer-events: none;
  z-index: 3;
}

/* 标题栏：深色、整条可拖。窗口本身不透明（未开 transparent），所以底色必须是不透明的 */
.bar {
  flex: 0 0 var(--band);
  display: flex;
  align-items: center;
  background: var(--panel-bg);
  cursor: move;
  user-select: none;
  -webkit-user-select: none;
}

/* 图铺满栏以外的那块；`flex-basis: 0` + `min-height: 0` 让它吃满剩余高度 */
.shot {
  flex: 1 1 0;
  min-height: 0;
  width: 100%;
  display: block;
  object-fit: fill;
  cursor: move;
  user-select: none;
  -webkit-user-select: none;
}

/* 三个按钮贴右、贴满栏高（高 = 24 = 一个按钮的高度） */
.tools {
  display: flex;
  align-self: stretch;
  margin-left: auto;
}

.tool {
  display: grid;
  place-items: center;
  width: 30px;
  height: 100%;
  padding: 0;
  border: 0;
  background: transparent;
  color: var(--panel-fg);
  cursor: pointer;
}

.tool:hover {
  background: var(--panel-hover);
}

.tool:active {
  background: var(--panel-active);
}

/* 分隔线用内阴影：`border-left` 会把 30 px 的按钮挤成 29 px */
.tool + .tool {
  box-shadow: inset 1px 0 0 var(--panel-line);
}

.tool svg {
  width: 14px;
  height: 14px;
  fill: none;
  stroke: currentColor;
  stroke-width: 1.3;
  stroke-linecap: round;
  stroke-linejoin: round;
}

/* 「已复制 / 已保存」：栏的左端，与按钮同一水平线，长了就省略 */
.hint {
  flex: 0 1 auto;
  min-width: 0;
  margin: 0 0 0 8px;
  overflow: hidden;
  color: var(--panel-fg-dim);
  font-size: 11px;
  line-height: 1.2;
  white-space: nowrap;
  text-overflow: ellipsis;
  pointer-events: none;
}
</style>
