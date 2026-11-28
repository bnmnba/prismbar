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
} from '../../services/maskService'
import type { MaskView } from '../../services/maskService'
import { applyScale, getMetrics, panelScale } from '../../services/uiService'

/**
 * 遮屏（GLOSSARY §3「遮屏」）。它渲染在**每块屏一个**的 `mask-N` 窗口里（ADR-017 §4.4 修订），
 * 铺屏、层级、焦点都在 Rust 的 `mask_window` / `overlay_service` 里，这一页只管三件事：
 * 写剩余秒数、画一条已过的进度、在允许的时刻给出「提前结束」。
 *
 * 每块屏各画一份同一组读数——时刻只有一份（`mask:*` 事件广播给所有窗口），
 * 居中落在各自那块屏的中央，不会像铺虚拟屏时那样把数字拆到两块屏的缝上。
 *
 * 所有判定都来自 Rust 给的三个时刻。这里既不自己数秒（`remaining--` 会因节流而偏），
 * 也不自己决定什么时候消失——到点由 1Hz 调度线程收窗子，本页只跟着 `mask:hidden` 清屏。
 */
const view = ref<MaskView | null>(null)
/** 渲染节拍：**每个整秒一次**（2026-11-28）。倒计时与进度线的最小单位都是秒，
 *  4Hz 只是让进度线看着更滑，代价是每秒白醒三次、每秒重排四次。 */
const now = ref(Date.now())
const error = ref<string | null>(null)

const unlisteners: UnlistenFn[] = []
let ticker: number | undefined

/** 踩到下一个整秒，再自己续。用 `setInterval(1000)` 会与墙上时钟差半拍且会累积漂移。 */
function startTicker() {
  stopTicker()
  // `+1` 是防"早到"：落到整秒之后 1 ms，不会读到上一秒而白跑一轮。
  ticker = window.setTimeout(() => {
    now.value = Date.now()
    startTicker()
  }, 1001 - (Date.now() % 1000))
}

/** 遮屏没显示就不走：覆盖层窗口是预热好一直藏着的，不该每秒醒一次。 */
function stopTicker() {
  if (ticker !== undefined) window.clearTimeout(ticker)
  ticker = undefined
}

const nowSeconds = computed(() => now.value / 1000)
const remaining = computed(() =>
  view.value === null ? 0 : secondsUntil(view.value.untilAt, nowSeconds.value),
)
const unlockIn = computed(() =>
  view.value === null ? 0 : secondsUntil(view.value.unlockAt, nowSeconds.value),
)
const progress = computed(() =>
  view.value === null
    ? 1
    : progressBetween(view.value.startedAt, view.value.untilAt, nowSeconds.value),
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

  // 首次触发时 `mask:shown` 可能早于本窗口加载完，所以主动取一次当前状态
  try {
    view.value = await getMaskState()
  } catch (reason) {
    console.error('[prismbar] 读取遮屏状态失败', reason)
  }

  unlisteners.push(
    await listen<MaskView>(MASK_SHOWN, (event) => {
      view.value = event.payload
      error.value = null
      // 从显示那一刻起按整秒走：读数与进度都是秒量，晚一拍就是差一秒
      now.value = Date.now()
      startTicker()
    }),
    await listen(MASK_HIDDEN, () => {
      view.value = null
      error.value = null
      stopTicker()
    }),
  )

  // 窗口是预热好的，挂载时可能本来就有一个遮屏在显示（`mask:shown` 早于本页加载完）
  if (view.value !== null) startTicker()
})

onUnmounted(() => {
  for (const unlisten of unlisteners) unlisten()
  stopTicker()
})
</script>

<template>
  <div class="mask-stage">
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
.mask-stage {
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

/*
 * 每秒跳一格，不做过渡（2026-11-28）：粒度到秒，进度线也就每秒长一截。
 * 顺带去掉 `transition: width`——ADR-010 禁止对 width 做过渡（每帧重排整条线）。
 */
.progress i {
  display: block;
  width: calc(var(--done) * 100%);
  height: 100%;
  background: var(--phase-short-break);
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
