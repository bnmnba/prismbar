<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref } from 'vue'
import {
  CLOCK_PERIOD_MAX,
  CLOCK_PERIOD_MIN,
  clockUnits,
  getClockBoard,
  readClock,
  saveClockBoard,
  splitPeriod,
  targetOf,
  targetOfItem,
} from '../../services/clockService'
import type { ClockBoard, ClockItem, ClockUnit } from '../../services/clockService'
import { newId } from '../../services/id'
import { formatMomentShort, formatSpan } from '../../services/format'
import { t } from '../../i18n'
import '../../styles/panel-page.css'

/**
 * 计时页（ADR-013）。
 *
 * 一条计时 = **内容 + 起点 + 周期**，而起点是从「此刻」记下来的、目标是「起点 + 周期」算出来的。
 * 没有"正计时 / 倒计时"两种条目：目标在未来读"还有多久"，目标过去了读"已过多久"，
 * 柱体画的永远是「已过 ÷ 周期」。周期**可以留空**——那就是无限倒计时，没有终点，
 * 只读"已过多久"，画不出比例也就不能上柱。
 */
const board = ref<ClockBoard>({ items: [], barId: null })
const now = ref(Date.now())
const busy = ref(false)
const failed = ref<string | null>(null)

const draftTitle = ref('')
const draftCount = ref('1')
const draftUnit = ref<ClockUnit>('day')

const editingId = ref<string | null>(null)
const editTitle = ref('')
const editCount = ref('')
const editUnit = ref<ClockUnit>('day')

let ticker: number | null = null

/**
 * 每个整秒刷新一次读数。
 *
 * 用"到下一个整秒还有多久"的 `setTimeout` 续自己，而不是 `setInterval(1000)`：
 * 后者的相位定在挂载那一刻，与墙上时钟差的这半拍会一直留着、还会随调度延迟累积。
 */
function scheduleTick() {
  // `+1` 是防"早到"：落到整秒之后 1 ms，不会读到上一秒而白跑一轮。
  ticker = window.setTimeout(() => {
    now.value = Date.now()
    scheduleTick()
  }, 1001 - (Date.now() % 1000))
}

/**
 * 目标的基准时刻：向下取整到分钟。
 *
 * 用"此刻"就会每秒往前走一步，预览上的目标时刻一直在跳；取整到分钟之后它一分钟跳一次，
 * 而且读数正好是整周期（"还有 25 分"，不是"还有 24 分 59 秒"）。
 */
const nowMinute = computed(() => Math.floor(now.value / 60_000) * 60_000)

/**
 * 正数输入 → 数字；空、0、非数字回 null。
 *
 * **小数是合法的**：3.5 时、1.5 天、0.5 年都是人会说的一句话。周期落盘时是一个整数秒数，
 * 小数只是输入时的写法，没必要逼用户先自己换算成 210 分。
 */
function parseCount(raw: string): number | null {
  const text = raw.trim()
  if (!/^(\d+\.?\d*|\.\d+)$/.test(text)) return null
  const value = Number(text)
  return Number.isFinite(value) && value > 0 ? value : null
}

/** 折算出来的秒数是否落在 1 秒…十年 之内；`null` 表示周期空着（合法）。 */
function periodProblem(seconds: number | null): string | null {
  if (seconds === null) return null
  if (!Number.isFinite(seconds) || seconds > CLOCK_PERIOD_MAX) return t('clock.periodMax')
  // 0.4 秒四舍五入成 0 秒：这不是"很短的一轮"，是没有周期
  if (seconds < CLOCK_PERIOD_MIN) return t('clock.periodMin')
  return null
}

/** 留空 = 没有周期（无限倒计时）。要分清"留空"与"填错"：前者合法，后者得报错。 */
const draftBlank = computed(() => draftCount.value.trim() === '')
const draftPeriod = computed(() => parseCount(draftCount.value))

/** 添加表单此刻会落盘的那一轮（小数周期在这里折成秒数）。 */
const draftRound = computed(() => roundOf(draftPeriod.value, draftUnit.value))
const draftProblem = computed(() => periodProblem(draftRound.value.durationSeconds))

/** 添加表单下的那行小字：起点 + 周期 = 目标；没有周期就说清"没有终点"。 */
const draftTargetMs = computed(() => {
  const { startedAt, durationSeconds } = draftRound.value
  return durationSeconds === null ? null : (startedAt + durationSeconds) * 1_000
})

async function commit(next: ClockBoard) {
  if (busy.value) return
  busy.value = true
  failed.value = null

  try {
    board.value = await saveClockBoard(next)
  } catch (error) {
    console.error('[prismbar] 保存计时失败', error)
    failed.value = typeof error === 'string' ? error : t('clock.saveFailed')
  } finally {
    busy.value = false
  }
}

function replace(item: ClockItem, patch: Partial<ClockItem>): ClockBoard {
  return {
    ...board.value,
    items: board.value.items.map((entry) =>
      entry.id === item.id ? { ...entry, ...patch } : entry,
    ),
  }
}

/**
 * 从"此刻"起一轮：起点 + 周期。
 *
 * `count = null` 是**没有终点**，不是"还没填"：起点仍然要记下来，读数才有得算。
 */
function roundOf(
  count: number | null,
  unit: ClockUnit,
): { startedAt: number; durationSeconds: number | null } {
  const startedAt = Math.floor(nowMinute.value / 1000)
  if (count === null) return { startedAt, durationSeconds: null }

  const targetMs = targetOf(nowMinute.value, count, unit)
  return { startedAt, durationSeconds: Math.round((targetMs - nowMinute.value) / 1000) }
}

async function addItem() {
  const title = draftTitle.value.trim()
  if (title === '' || busy.value) return

  // 留空是合法的"没有终点"；填了却读不懂才是错误
  if (!draftBlank.value && draftPeriod.value === null) {
    failed.value = t('clock.periodBad')
    return
  }

  const round = roundOf(draftPeriod.value, draftUnit.value)
  const problem = periodProblem(round.durationSeconds)
  if (problem !== null) {
    failed.value = problem
    return
  }

  await commit({
    ...board.value,
    items: [...board.value.items, { id: newId(), title, ...round }],
  })

  if (failed.value === null) draftTitle.value = ''
}

/** ⟲ 重开一轮：起点挪到此刻，周期不变（没有周期的那条就是"从此刻开始算"）。 */
async function restart(item: ClockItem) {
  await commit(replace(item, { startedAt: Math.floor(nowMinute.value / 1000) }))
}

/** 「上柱」是单选：同一时刻柱体上只有一条计时。再按一次取消。 */
async function toggleBar(item: ClockItem) {
  if (busy.value) return
  await commit({ ...board.value, barId: board.value.barId === item.id ? null : item.id })
}

async function remove(item: ClockItem) {
  if (busy.value) return
  await commit({
    items: board.value.items.filter((entry) => entry.id !== item.id),
    barId: board.value.barId === item.id ? null : board.value.barId,
  })
}

function startEdit(item: ClockItem) {
  if (editingId.value === item.id) {
    editingId.value = null
    return
  }
  const shown = item.durationSeconds === null ? null : splitPeriod(item.durationSeconds)
  editingId.value = item.id
  editTitle.value = item.title
  editCount.value = shown === null ? '' : String(shown.value)
  editUnit.value = shown === null ? 'day' : shown.unit
}

async function commitEdit(item: ClockItem) {
  const title = editTitle.value.trim()
  if (title === '') {
    failed.value = t('clock.titleRequired')
    return
  }

  const blank = editCount.value.trim() === ''
  const count = parseCount(editCount.value)
  if (!blank && count === null) {
    failed.value = t('clock.periodBad')
    return
  }

  const next = roundOf(blank ? null : count, editUnit.value)
  const problem = periodProblem(next.durationSeconds)
  if (problem !== null) {
    failed.value = problem
    return
  }

  const patch: Partial<ClockItem> = { title }
  if (next.durationSeconds !== item.durationSeconds) {
    // 周期变了就从现在重开一轮：起点还按旧周期摆着，柱体的分母与这一轮就对不上了。
    // 只改名字时周期不变，起点也不动（否则改个错字会把整轮重来）。
    patch.durationSeconds = next.durationSeconds
    patch.startedAt = next.startedAt
  }

  editingId.value = null
  await commit(replace(item, patch))
}

function reading(item: ClockItem) {
  return readClock(item, now.value)
}

/** 卡片上的目标时刻；没有周期的那条没有目标，模板里只在有周期时读它。 */
function targetLabel(item: ClockItem): string {
  const targetMs = targetOfItem(item)
  return targetMs === null ? '' : formatMomentShort(targetMs / 1000)
}

onMounted(async () => {
  try {
    board.value = await getClockBoard()
  } catch (error) {
    console.error('[prismbar] 读取计时失败', error)
    failed.value = t('clock.loadFailed')
  }

  // 读数最小刻度是分，但"还有 1 分"要能自己变成"已过 1 分"，所以按秒刷新
  scheduleTick()
})

onUnmounted(() => {
  if (ticker !== null) window.clearTimeout(ticker)
})
</script>

<template>
  <div class="clock-page">
    <div class="add">
      <input
        v-model="draftTitle"
        class="pg-field"
        type="text"
        :placeholder="t('clock.titlePlaceholder')"
        :disabled="busy"
        @keydown.enter.prevent="addItem"
      />
    </div>

    <div class="add">
      <input
        v-model="draftCount"
        class="pg-field is-count"
        type="text"
        inputmode="decimal"
        :placeholder="t('clock.countPlaceholder')"
        :disabled="busy"
        @keydown.enter.prevent="addItem"
      />
      <select v-model="draftUnit" class="pg-field is-unit" :disabled="busy">
        <option v-for="unit in clockUnits()" :key="unit.key" :value="unit.key">
          {{ unit.label }}
        </option>
      </select>
      <button
        class="pg-btn"
        type="button"
        :disabled="busy || draftTitle.trim() === ''"
        @click="addItem"
      >
        {{ t('clock.add') }}
      </button>
    </div>

    <p class="pg-note">
      <template v-if="draftProblem !== null">{{ draftProblem }}</template>
      <template v-else-if="draftTargetMs !== null">
        {{ t('clock.target', { time: formatMomentShort(draftTargetMs / 1000) }) }}
      </template>
      <template v-else-if="draftBlank">{{ t('clock.noPeriod') }}</template>
      <template v-else>{{ t('clock.periodHint') }}</template>
    </p>

    <p v-if="failed !== null" class="pg-note is-error">{{ failed }}</p>

    <ul class="list">
      <li
        v-for="item in board.items"
        :key="item.id"
        class="card"
        :class="{ 'is-near': reading(item).near }"
      >
        <div class="head">
          <span class="title">{{ item.title }}</span>
          <span class="num" :class="{ 'is-over': reading(item).overdue }">
            {{ reading(item).text }}
          </span>
        </div>

        <p class="meta">
          <template v-if="item.durationSeconds !== null">
            {{
              t('clock.cardWithPeriod', {
                target: targetLabel(item),
                period: formatSpan(item.durationSeconds * 1000),
              })
            }}
          </template>
          <template v-else>
            {{ t('clock.cardNoEnd', { start: formatMomentShort(item.startedAt) }) }}
          </template>
        </p>

        <div class="ops">
          <button
            class="pg-icon"
            type="button"
            :title="t('clock.restart')"
            @click="restart(item)"
          >
            ⟲
          </button>
          <button class="pg-icon" type="button" :title="t('clock.edit')" @click="startEdit(item)">
            ✎
          </button>
          <span class="grow" />
          <button
            class="pg-btn is-ghost"
            type="button"
            :class="{ 'is-on': board.barId === item.id }"
            :disabled="busy || item.durationSeconds === null"
            :title="
              item.durationSeconds === null ? t('clock.toBarDisabled') : t('clock.toBarTitle')
            "
            @click="toggleBar(item)"
          >
            {{ t('clock.toBar') }}
          </button>
          <button class="pg-icon is-danger" type="button" :title="t('clock.remove')" @click="remove(item)">
            ✕
          </button>
        </div>

        <div v-if="editingId === item.id" class="edit">
          <div class="add">
            <input
              v-model="editTitle"
              class="pg-field"
              type="text"
              :disabled="busy"
              @keydown.enter.prevent="commitEdit(item)"
            />
          </div>
          <div class="add">
            <input
              v-model="editCount"
              class="pg-field is-count"
              type="text"
              inputmode="decimal"
              :disabled="busy"
              @keydown.enter.prevent="commitEdit(item)"
            />
            <select v-model="editUnit" class="pg-field is-unit" :disabled="busy">
              <option v-for="unit in clockUnits()" :key="unit.key" :value="unit.key">
                {{ unit.label }}
              </option>
            </select>
          </div>
          <div class="add">
            <span class="hint">{{ t('clock.editHint') }}</span>
            <button class="pg-btn" type="button" :disabled="busy" @click="commitEdit(item)">
              {{ t('clock.save') }}
            </button>
          </div>
        </div>
      </li>
    </ul>
    <p v-if="board.items.length === 0" class="pg-empty">{{ t('clock.empty') }}</p>

    <p v-if="board.items.length > 0" class="pg-note">{{ t('clock.footer') }}</p>
  </div>
</template>

<style scoped>
.add {
  display: flex;
  align-items: center;
  gap: calc(6 * var(--vpx));
  margin-bottom: calc(6 * var(--vpx));
}

/* 数值靠右、单位跟手：读起来是"25 分"，不是"25 ｜ 分"两截 */
.is-count {
  flex: 0 0 calc(48 * var(--vpx));
  text-align: right;
  font-variant-numeric: tabular-nums;
}

.is-unit {
  flex: 0 0 calc(58 * var(--vpx));
  padding-right: 0;
}

.grow {
  flex: 1 1 auto;
}

.list {
  margin: calc(8 * var(--vpx)) 0 0;
  padding: 0;
  list-style: none;
}

.card {
  padding: calc(6 * var(--vpx)) calc(8 * var(--vpx));
  border: 1px solid var(--panel-line);
  border-bottom: 0;
}

.list > li:last-child {
  border-bottom: 1px solid var(--panel-line);
}

/* 快到了：只换标题与描边，不改读数色（读数要一直读得清） */
.card.is-near {
  border-color: var(--phase-focus);
}

.card.is-near .title {
  color: var(--phase-focus);
}

.head {
  display: flex;
  align-items: baseline;
  gap: calc(8 * var(--vpx));
}

.title {
  flex: 1 1 auto;
  min-width: 0;
  overflow-wrap: anywhere;
  font-size: var(--font-title);
}

/* 一页里最大的字：读数是这条计时唯一的"答案" */
.num {
  flex: 0 0 auto;
  font-size: var(--font-num);
  font-variant-numeric: tabular-nums;
}

/* 已过目标时刻：与柱体的红同源，读的时候不必再心算 */
.num.is-over {
  color: var(--tone-overdue);
}

.meta {
  margin: calc(2 * var(--vpx)) 0 0;
  color: var(--panel-fg-dim);
  font-size: var(--font-meta);
  font-variant-numeric: tabular-nums;
}

.ops {
  display: flex;
  align-items: center;
  gap: calc(4 * var(--vpx));
  margin-top: calc(6 * var(--vpx));
}

.edit {
  display: flex;
  flex-direction: column;
  gap: calc(6 * var(--vpx));
  margin-top: calc(6 * var(--vpx));
}

.edit .add:last-child {
  margin-bottom: 0;
}

.hint {
  flex: 1 1 auto;
  color: var(--panel-fg-dim);
  font-size: var(--font-meta);
}
</style>
