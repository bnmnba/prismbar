<script setup lang="ts">
import { computed, nextTick, onMounted, ref, watch } from 'vue'
import { DECIMAL_SCALE, calculate } from '../../services/calcService'
import type { CalcOutcome } from '../../services/calcService'
import { t } from '../../i18n'
import '../../styles/panel-page.css'

/**
 * 计算器页（ADR-014）。
 *
 * 它是**算式**计算器，不是"按一步算一步"的口袋计算器：上面那串文字是唯一输入，
 * `=` 只负责把它算出来。结果行永远对应上面这串算式——改一个字符结果就撤掉，
 * 没有隐藏的累加器，也就没有"上一次的结果悄悄参与了这一次"。
 */
const expression = ref('')
const outcome = ref<CalcOutcome | null>(null)
const failure = ref<string | null>(null)
const field = ref<HTMLInputElement | null>(null)

/**
 * 「=」之后的下一个字符键开一道**新**算式，而不是接到旧算式尾巴上。
 *
 * 不这样就会静默算错：`1+2` 算完按 3，算式成了 `1+23`，结果是 26——用户以为在算 3。
 * 只对字符键生效；`C`、`⌫` 与键盘直接改字都算"我在编辑这一串"，不是"重开一道"。
 */
const replaceOnNextKey = ref(false)

/** 一个键要么插一串字符，要么做一个动作——两种形状分开，`press` 里才不用判空。 */
type CalcKey =
  | { label: string; insert: string; action: null; tone: 'digit' }
  | { label: string; insert: null; action: 'clear' | 'back' | 'equal'; tone: 'dim' | 'equal' }

/**
 * 键位：四列五行，运算符靠右、`=` 在右下角。
 *
 * 显示的是 × ÷ −，插进算式的是 * / -：算式里只存一种字符（见 `canonical`）。
 */
const KEYS: CalcKey[] = [
  { label: '(', insert: '(', action: null, tone: 'digit' },
  { label: ')', insert: ')', action: null, tone: 'digit' },
  { label: '⌫', insert: null, action: 'back', tone: 'dim' },
  { label: 'C', insert: null, action: 'clear', tone: 'dim' },

  { label: '7', insert: '7', action: null, tone: 'digit' },
  { label: '8', insert: '8', action: null, tone: 'digit' },
  { label: '9', insert: '9', action: null, tone: 'digit' },
  { label: '÷', insert: '/', action: null, tone: 'digit' },

  { label: '4', insert: '4', action: null, tone: 'digit' },
  { label: '5', insert: '5', action: null, tone: 'digit' },
  { label: '6', insert: '6', action: null, tone: 'digit' },
  { label: '×', insert: '*', action: null, tone: 'digit' },

  { label: '1', insert: '1', action: null, tone: 'digit' },
  { label: '2', insert: '2', action: null, tone: 'digit' },
  { label: '3', insert: '3', action: null, tone: 'digit' },
  { label: '−', insert: '-', action: null, tone: 'digit' },

  { label: '0', insert: '0', action: null, tone: 'digit' },
  { label: '.', insert: '.', action: null, tone: 'digit' },
  { label: '+', insert: '+', action: null, tone: 'digit' },
  { label: '=', insert: null, action: 'equal', tone: 'equal' },
]

/** 除不尽时前面加「≈」：一个字符就能说明"这个数不完整"。 */
const resultText = computed(() => {
  const result = outcome.value
  if (result === null) return ''
  return result.exact ? result.text : `≈ ${result.text}`
})

/**
 * 结果行下面那句话：出错说错在哪，算完说这个数准不准，什么都没有时说怎么用。
 * 三句占同一行位置，切换时页面不跳。
 */
const feedText = computed(() => {
  if (failure.value !== null) return failure.value
  const result = outcome.value
  if (result !== null) {
    return result.exact
      ? t('calc.exact')
      : t('calc.rounded', { n: DECIMAL_SCALE })
  }
  return t('calc.help')
})

const feedFailed = computed(() => failure.value !== null)

/** 光标位置。输入框还没渲染时按"末尾"算——这是位置，不是数据。 */
function caret(): { start: number; end: number } {
  const input = field.value
  if (input === null) {
    const end = expression.value.length
    return { start: end, end }
  }
  const start = input.selectionStart ?? input.value.length
  return { start, end: input.selectionEnd ?? start }
}

/** 把 `[start, end)` 换成 `text`，光标落在替换之后。插入、删除、清空共用这一条通路。 */
function replaceRange(start: number, end: number, text: string) {
  expression.value = expression.value.slice(0, start) + text + expression.value.slice(end)

  const at = start + text.length
  void nextTick(() => {
    const input = field.value
    if (input === null) return
    input.focus()
    input.setSelectionRange(at, at)
  })
}

function insertText(text: string) {
  // 「=」之后的第一个字符 = 开新算式（见 `replaceOnNextKey`）
  if (replaceOnNextKey.value) {
    replaceRange(0, expression.value.length, text)
    return
  }

  const { start, end } = caret()
  replaceRange(start, end, text)
}

function backspace() {
  const { start, end } = caret()
  // 有选区就删选区，没有就退一个字符
  replaceRange(start === end ? Math.max(0, start - 1) : start, end, '')
}

function run() {
  const result = calculate(expression.value)
  if (!result.ok) {
    failure.value = result.message
    outcome.value = null
    return
  }

  failure.value = null
  outcome.value = { text: result.text, exact: result.exact }
  replaceOnNextKey.value = true
}

function press(key: CalcKey) {
  if (key.action === null) {
    insertText(key.insert)
    return
  }

  if (key.action === 'back') {
    backspace()
    return
  }

  if (key.action === 'equal') {
    run()
    return
  }

  replaceRange(0, expression.value.length, '')
}

/** 按键不抢焦点：抢走之后光标位置就没了，下一次按下只能追加到末尾。 */
function keepFocus(event: MouseEvent) {
  event.preventDefault()
  field.value?.focus()
}

// 算式一改，上一次的结果就不再属于它；正在编辑这一串，也就不是"重开一道"
watch(expression, () => {
  outcome.value = null
  failure.value = null
  replaceOnNextKey.value = false
})

onMounted(() => {
  field.value?.focus()
})
</script>

<template>
  <div class="calc">
    <div class="line">
      <input
        ref="field"
        v-model="expression"
        class="pg-field expr"
        type="text"
        :placeholder="t('calc.placeholder')"
        spellcheck="false"
        autocomplete="off"
        maxlength="1000"
        @keydown.enter.prevent="run"
      />
    </div>

    <div class="out">{{ resultText }}</div>

    <p class="pg-note feed" :class="{ 'is-error': feedFailed }">{{ feedText }}</p>

    <div class="pad">
      <button
        v-for="key in KEYS"
        :key="key.label"
        class="key"
        type="button"
        :class="{ 'is-dim': key.tone === 'dim', 'is-equal': key.tone === 'equal' }"
        @mousedown="keepFocus"
        @click="press(key)"
      >
        {{ key.label }}
      </button>
    </div>
  </div>
</template>

<style scoped>
.line {
  display: flex;
  align-items: center;
}

/* 算式与结果都右对齐：计算器的语感是"右边是数" */
.expr {
  text-align: right;
  font-variant-numeric: tabular-nums;
}

/*
 * 结果行定高两行、内部滚动：位数多的时候是它自己滚，按键区不动。
 * 换行用 `anywhere`——算出来多少位就得读得到多少位，宁可折行也不横向截断。
 */
.out {
  box-sizing: border-box;
  height: calc(50 * var(--vpx));
  margin-top: calc(6 * var(--vpx));
  overflow-y: auto;
  color: var(--panel-fg);
  font-size: var(--font-num);
  font-variant-numeric: tabular-nums;
  line-height: 1.2;
  text-align: right;
  overflow-wrap: anywhere;
}

.out::-webkit-scrollbar {
  width: var(--scrollbar-gutter);
  height: var(--scrollbar-gutter);
}

.out::-webkit-scrollbar-track,
.out::-webkit-scrollbar-corner {
  background: transparent;
}

.out::-webkit-scrollbar-button {
  display: none;
  width: 0;
  height: 0;
}

.out::-webkit-scrollbar-thumb {
  border: var(--scrollbar-inset) solid transparent;
  background-color: var(--scrollbar-thumb);
  background-clip: content-box;
}

.out::-webkit-scrollbar-thumb:hover {
  background-color: var(--scrollbar-thumb-hover);
}

/* 一句提示占两行位置：三条文案互相替换时按键区不上下跳 */
.feed {
  min-height: calc(32 * var(--vpx));
}

.pad {
  display: grid;
  grid-template-columns: repeat(4, 1fr);
  gap: calc(6 * var(--vpx));
  margin-top: calc(8 * var(--vpx));
}

/* 键比普通按钮高：它要连按，20 vpx 的条太薄 */
.key {
  box-sizing: border-box;
  height: calc(28 * var(--vpx));
  padding: 0;
  border: 1px solid var(--panel-line);
  background: transparent;
  color: var(--panel-fg);
  font: inherit;
  font-size: var(--btn-font);
  line-height: 1;
  cursor: pointer;
}

.key:hover {
  background: var(--panel-hover);
}

.key:active {
  background: var(--panel-active);
}

/* 编辑键（C / ⌫）：不作为常驻视觉重点，但字形本身已经说明它们不同 */
.key.is-dim {
  color: var(--panel-fg-dim);
}

.key.is-equal {
  border-color: var(--panel-fg);
}
</style>
