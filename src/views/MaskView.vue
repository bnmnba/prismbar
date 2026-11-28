<script setup lang="ts">
import MaskStage from '../components/overlay/MaskStage.vue'

/**
 * 遮屏窗口（ADR-017 §4.4 修订）：**一块屏一个**，label 是 `mask-0`、`mask-1`……
 *
 * 它不再是 `overlay` 窗口的一种模式。那个窗口铺的是**虚拟屏**（所有屏的外接矩形），
 * 两块屏尺寸或高度不一致时它的中点落在缝上、顶边只压在最高那块屏上；混合 DPI 下
 * 另一块屏的字还会糊。所以遮屏按屏切分，每块屏各自铺满、各自居中。
 *
 * 页面本身不需要知道自己盖的是哪块屏：时刻、进度、按钮全来自同一份 `mask:*` 事件，
 * 倒计时用 `inset: 0` 的那一层居中，天然落在本屏中央。
 */
</script>

<template>
  <MaskStage />
</template>
