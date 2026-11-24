<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref } from 'vue'
import { listen } from '@tauri-apps/api/event'
import type { UnlistenFn } from '@tauri-apps/api/event'
import {
  MASK_HIDDEN,
  MASK_SHOWN,
  dismissMask,
  getMaskState,
  progressBetween,
  secondsUntil,
} from '../services/maskService'
import type { MaskView } from '../services/maskService'
import { applyScale, getMetrics, panelScale } from '../services/uiService'

/**
 * 遮屏窗口（GLOSSARY §3「遮屏」）。它只做三件事：把剩余秒数写出来、
 * 画一条已经过去的进度、在允许的时刻给出"提前结束"。
 *
 * 所有判定都来自 Rust 给的三个时刻。这里既不自己数秒（`remaining--` 会因节流而偏），
 * 也不自己决定什么时候消失——到点由 Rust 收窗子，本页只跟着 `mask:hidden` 清屏。
 */
const view = ref<MaskView | null>(null)
/** 渲染节拍：4Hz 足够让进度线平滑，又不至于每秒重排几十次。 */
const now = ref(Date.now())
const error = ref<string | null>(null)

const unlisteners: UnlistenFn[] = []
let ticker: number | undefined

const nowSeconds = computed(() => now.value / 1000)
const remaining = computed(() =>
  view.value === null ? 0 : secondsUntil(view.value.untilAt, nowSeconds.value),
)
const unlockIn = computed(() =>
  view.value === null ? 0 : secondsUntil(view.value.unlockAt, nowSeconds.value),
)
const progress = computed(() =>
  view.value === null ? 1 : progressBetween(view.value.startedAt, view.value.untilAt, nowSeconds.value),
)
const canDismiss = computed(
  () => view.value !== null && view.value.unlockable && unlockIn.value === 0,
)

const dismissLabel = computed(() => {
  if (view.value === null) return ''
  if (!view.value.unlockable) return '这次不允许提前结束'
  if (unlockIn.value > 0) return `${unlockIn.value} 秒后可提前结束`
  return '提前结束'
})

async function dismiss() {
  error.value = null
  try {
    await dismissMask()
  } catch (reason) {
    // Rust 拒绝时说清了还差几秒；这里原样显示，不自己编一句
    error.value = String(reason)
  }
}

onMounted(async () => {
  // 缩放与面板同一口径：遮屏是文字，不跟着 uiScale 缩小（ADR-011 §2.7）
  try {
    const metrics = await getMetrics()
    applyScale(panelScale(metrics.scale))
  } catch (reason) {
    console.error('[prismbar] 读取界面度量失败', reason)
  }

  // 首次触发时 `mask:shown` 一定早于本窗口加载完，所以主动取一次当前状态
  try {
    view.value = await getMaskState()
  } catch (reason) {
    console.error('[prismbar] 读取遮屏状态失败', reason)
  }

  unlisteners.push(
    await listen<MaskView>(MASK_SHOWN, (event) => {
      view.value = event.payload
      error.value = null
    }),
    await listen(MASK_HIDDEN, () => {
      view.value = null
      error.value = null
    }),
  )

  ticker = window.setInterval(() => {
    now.value = Date.now()
  }, 250)
})

onUnmounted(() => {
  for (const unlisten of unlisteners) unlisten()
  if (ticker !== undefined) window.clearInterval(ticker)
})
</script>

<template>
  <div class="mask" @contextmenu.prevent>
    <div class="progress" aria-hidden="true">
      <i :style="{ '--done': String(progress) }" />
    </div>

    <main v-if="view !== null" class="stage">
      <p class="count">{{ remaining }}</p>
      <p class="lead">抬起头，目光注视 6 米以外的远处，保持至少20秒（是健康用眼 20-20-20 的建议值）。</p>
      <p class="note">
        自行消失的全屏遮屏是护眼的提醒。遮罩消失，休息继续，请休息至下一个番茄钟开始。遮屏多久是「护眼提醒」里设的秒数。
      </p>

      <button
        class="dismiss"
        type="button"
        :disabled="!canDismiss"
        @click="dismiss"
      >
        {{ dismissLabel }}
      </button>
      <p v-if="error !== null" class="error">{{ error }}</p>
    </main>
  </div>
</template>

<style scoped>
/* 满屏压暗：透明窗口的底色必须由这里画，否则会漏出桌面 */
.mask {
  position: fixed;
  inset: 0;
  display: flex;
  align-items: center;
  justify-content: center;
  overflow: hidden;
  background: var(--mask-bg);
  color: var(--mask-fg);
  font-size: calc(12 * var(--vpx));
  line-height: 1.6;
  user-select: none;
  -webkit-user-select: none;
}

/* 已经过去的那一段，贴着屏幕顶边，2 vpx 高的直角线 */
.progress {
  position: fixed;
  top: 0;
  left: 0;
  right: 0;
  height: calc(2 * var(--vpx));
  background: rgba(255, 255, 255, 0.12);
}

.progress i {
  display: block;
  width: calc(var(--done) * 100%);
  height: 100%;
  background: var(--phase-short-break);
  transition: width 0.25s linear;
}

.stage {
  display: flex;
  flex-direction: column;
  align-items: center;
  padding: 0 calc(24 * var(--vpx));
  text-align: center;
}

/* 倒计时是这一页唯一的主角：数字要一眼读到，且宽度不随位数跳动 */
.count {
  margin: 0;
  font-size: calc(64 * var(--vpx));
  font-weight: 600;
  line-height: 1.1;
  font-variant-numeric: tabular-nums;
}

.lead {
  margin: calc(6 * var(--vpx)) 0 0;
  font-size: calc(14 * var(--vpx));
}

.note {
  margin: calc(4 * var(--vpx)) 0 calc(20 * var(--vpx));
  color: rgba(242, 243, 245, 0.55);
  font-size: calc(12 * var(--vpx));
}

/* 与面板同一套按钮语言：直角、透明底、1px 细线，不用实心反白（tokens.css --btn-*） */
.dismiss {
  height: calc(28 * var(--vpx));
  padding: 0 calc(16 * var(--vpx));
  border: 1px solid rgba(242, 243, 245, 0.45);
  background: transparent;
  color: var(--mask-fg);
  font: inherit;
  cursor: pointer;
}

.dismiss:hover:not(:disabled) {
  border-color: var(--mask-fg);
  background: rgba(255, 255, 255, 0.06);
}

.dismiss:disabled {
  border-color: rgba(242, 243, 245, 0.16);
  color: rgba(242, 243, 245, 0.45);
  cursor: default;
}

.error {
  margin: calc(10 * var(--vpx)) 0 0;
  color: var(--alert);
  font-size: calc(11 * var(--vpx));
}
</style>
