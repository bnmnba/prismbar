<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref } from 'vue'
import {
  getClockBoard,
  readClock,
  saveClockBoard,
} from '../../services/clockService'
import type { ClockBoard, ClockDirection, ClockItem } from '../../services/clockService'
import { newId } from '../../services/id'
import { formatMoment, formatSpan } from '../../services/format'
import '../../styles/panel-page.css'

/**
 * 计时页（ADR-013）。
 *
 * 一件事一个锚点时刻：**倒计时**读"还有多久"（柱体画已过占比），**正计时**读"距锚点
 * 过了多久"（没有总长，所以不能上柱）。读数与比例都是按 `Date.now()` 现算的派生量，
 * 落盘的只有锚点与这一轮的时长。
 */
const board = ref<ClockBoard>({ items: [], barId: null })
const now = ref(Date.now())
const busy = ref(false)
const failed = ref<string | null>(null)

const draftTitle = ref('')
const draftDate = ref('')
const draftTime = ref('')
const draftDirection = ref<ClockDirection>('until')

const editingId = ref<string | null>(null)
const editDate = ref('')
const editTime = ref('')

let ticker: number | null = null

const hasCountUp = computed(() => board.value.items.some((item) => item.direction === 'since'))

function pad(value: number): string {
  return String(value).padStart(2, '0')
}

function toDateInput(ms: number): string {
  const at = new Date(ms)
  return `${at.getFullYear()}-${pad(at.getMonth() + 1)}-${pad(at.getDate())}`
}

function toTimeInput(ms: number): string {
  const at = new Date(ms)
  return `${pad(at.getHours())}:${pad(at.getMinutes())}`
}

/** `2026-11-23` + `21:30` → 本地时区的毫秒时刻。缺一个就返回 null，不猜。 */
function parseMoment(date: string, time: string): number | null {
  if (date === '' || time === '') return null
  const at = new Date(`${date}T${time}`)
  return Number.isNaN(at.getTime()) ? null : at.getTime()
}

async function commit(next: ClockBoard) {
  if (busy.value) return
  busy.value = true
  failed.value = null

  try {
    board.value = await saveClockBoard(next)
  } catch (error) {
    console.error('[prismbar] 保存计时失败', error)
    failed.value = typeof error === 'string' ? error : '保存计时失败'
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

async function addItem() {
  const title = draftTitle.value.trim()
  if (title === '' || busy.value) return

  const anchorMs = parseMoment(draftDate.value, draftTime.value)
  if (anchorMs === null) {
    failed.value = '日期与时刻都要填'
    return
  }

  let durationSeconds: number | null = null
  if (draftDirection.value === 'until') {
    const span = anchorMs - Date.now()
    // 目标在过去就没有"还有多久"：那条柱会立刻满格，读数也没有意义
    if (span < 60_000) {
      failed.value = '倒计时的目标时刻至少要在 1 分钟后'
      return
    }
    durationSeconds = Math.round(span / 1000)
  }

  await commit({
    ...board.value,
    items: [
      ...board.value.items,
      {
        id: newId(),
        title,
        anchorAt: Math.floor(anchorMs / 1000),
        direction: draftDirection.value,
        durationSeconds,
      },
    ],
  })

  if (failed.value === null) {
    draftTitle.value = ''
    resetDraftMoment()
  }
}

/** ⟲ 重置：正计时把锚点挪到此刻（刚做过，重新从 0 算）；倒计时重开一轮完整长度。 */
async function reset(item: ClockItem) {
  const nowSeconds = Math.floor(Date.now() / 1000)
  const anchorAt =
    item.direction === 'until' ? nowSeconds + (item.durationSeconds ?? 0) : nowSeconds

  await commit(replace(item, { anchorAt }))
}

/**
 * ⇅ 反向：方向换了，锚点的含义也跟着换（正计时的锚点是起点，倒计时是终点），
 * 所以顺带从此刻重新开一轮——只翻方向会立刻读出一个"已过 0 分"或"已过很久"的假读数。
 */
async function flip(item: ClockItem) {
  const nowMs = Date.now()
  const nowSeconds = Math.floor(nowMs / 1000)

  if (item.direction === 'until') {
    await commit(replace(item, { direction: 'since', anchorAt: nowSeconds, durationSeconds: null }))
    return
  }

  // 正 → 倒：拿"锚点到此刻"的长度当这一轮时长，用户看到的是同一件事的"还有多久"
  const span = Math.max(60, Math.round(Math.abs(nowMs - item.anchorAt * 1000) / 60_000) * 60)
  await commit(
    replace(item, {
      direction: 'until',
      anchorAt: nowSeconds + span,
      durationSeconds: span,
    }),
  )
}

/** 「上柱」是单选：同一时刻柱体上只有一条计时。再按一次取消。 */
async function toggleBar(item: ClockItem) {
  if (item.direction !== 'until' || busy.value) return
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
  const ms = item.anchorAt * 1000
  editDate.value = toDateInput(ms)
  editTime.value = toTimeInput(ms)
  editingId.value = item.id
}

async function commitEdit(item: ClockItem) {
  const ms = parseMoment(editDate.value, editTime.value)
  if (ms === null) {
    failed.value = '日期与时刻都要填'
    return
  }
  editingId.value = null
  await commit(replace(item, { anchorAt: Math.floor(ms / 1000) }))
}

function reading(item: ClockItem) {
  return readClock(item, now.value)
}

function resetDraftMoment() {
  const ms = Date.now()
  draftDate.value = toDateInput(ms)
  draftTime.value = toTimeInput(ms)
}

onMounted(async () => {
  resetDraftMoment()

  try {
    board.value = await getClockBoard()
  } catch (error) {
    console.error('[prismbar] 读取计时失败', error)
    failed.value = '读取计时失败'
  }

  // 读数最小刻度是分，但"还有 1 分"要能自己变成"已过 1 分"，所以按秒刷新
  ticker = window.setInterval(() => {
    now.value = Date.now()
  }, 1000)
})

onUnmounted(() => {
  if (ticker !== null) window.clearInterval(ticker)
})
</script>

<template>
  <div class="clock-page">
    <div class="add">
      <input
        v-model="draftTitle"
        class="pg-field"
        type="text"
        placeholder="要计时的事"
        :disabled="busy"
        @keydown.enter.prevent="addItem"
      />
    </div>

    <div class="add">
      <input v-model="draftDate" class="pg-field" type="date" :disabled="busy" />
      <input v-model="draftTime" class="pg-field is-time" type="time" step="60" :disabled="busy" />
    </div>

    <div class="add">
      <button
        class="pg-btn is-ghost"
        type="button"
        :class="{ 'is-on': draftDirection === 'until' }"
        @click="draftDirection = 'until'"
      >
        倒计时
      </button>
      <button
        class="pg-btn is-ghost"
        type="button"
        :class="{ 'is-on': draftDirection === 'since' }"
        @click="draftDirection = 'since'"
      >
        正计时
      </button>
      <span class="grow" />
      <button class="pg-btn" type="button" :disabled="busy || draftTitle.trim() === ''" @click="addItem">
        添加
      </button>
    </div>
    <p class="pg-note">倒计时读「还有多久」，正计时读「距锚点过了多久」。</p>

    <p v-if="failed !== null" class="pg-note is-error">{{ failed }}</p>

    <ul class="list">
      <li v-for="item in board.items" :key="item.id" class="card" :class="{ 'is-near': reading(item).near }">
        <div class="head">
          <span class="title">{{ item.title }}</span>
          <span class="badge">{{ item.direction === 'until' ? '倒计时' : '正计时' }}</span>
        </div>

        <div class="num">{{ reading(item).text }}</div>

        <p class="meta">
          {{ item.direction === 'until' ? '目标' : '锚点' }} {{ formatMoment(item.anchorAt) }}
          <template v-if="item.durationSeconds !== null">
            · 时长 {{ formatSpan(item.durationSeconds * 1000) }}
          </template>
        </p>

        <div class="ops">
          <button class="pg-icon" type="button" title="重置：从现在重新开始一轮" @click="reset(item)">
            ⟲
          </button>
          <button class="pg-icon" type="button" title="反向，并从此刻重新开始" @click="flip(item)">
            ⇅
          </button>
          <button class="pg-icon" type="button" title="改锚点时刻" @click="startEdit(item)">✎</button>
          <span class="grow" />
          <button
            class="pg-btn is-ghost"
            type="button"
            :class="{ 'is-on': board.barId === item.id }"
            :disabled="item.direction === 'since' || busy"
            :title="item.direction === 'since' ? '正计时没有总长，柱体画不出比例' : '把这条的进度放到柱体上'"
            @click="toggleBar(item)"
          >
            上柱
          </button>
          <button class="pg-icon is-danger" type="button" title="删除" @click="remove(item)">✕</button>
        </div>

        <div v-if="editingId === item.id" class="add is-edit">
          <input v-model="editDate" class="pg-field" type="date" :disabled="busy" />
          <input v-model="editTime" class="pg-field is-time" type="time" step="60" :disabled="busy" />
          <button class="pg-btn" type="button" :disabled="busy" @click="commitEdit(item)">保存</button>
        </div>
      </li>
    </ul>
    <p v-if="board.items.length === 0" class="pg-empty">还没有计时条目，在上面加一条。</p>

    <p v-if="hasCountUp" class="pg-note">
      正计时没有总长，画不出比例；柱体上同时只有一条。
    </p>
  </div>
</template>

<style scoped>
.add {
  display: flex;
  align-items: center;
  gap: calc(6 * var(--vpx));
  margin-bottom: calc(6 * var(--vpx));
}

.is-edit {
  margin-top: calc(6 * var(--vpx));
  margin-bottom: 0;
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

/* 倒计时进入三天内：只换标题与描边，不改读数色（读数要一直读得清） */
.card.is-near {
  border-color: var(--phase-focus);
}

.card.is-near .title {
  color: var(--phase-focus);
}

.head {
  display: flex;
  align-items: baseline;
  gap: calc(6 * var(--vpx));
}

.title {
  flex: 1 1 auto;
  min-width: 0;
  overflow-wrap: anywhere;
}

.badge {
  flex: 0 0 auto;
  color: var(--panel-fg-dim);
  font-size: calc(10 * var(--vpx));
}

.num {
  margin-top: calc(4 * var(--vpx));
  font-size: calc(16 * var(--vpx));
  font-variant-numeric: tabular-nums;
}

.meta {
  margin: calc(2 * var(--vpx)) 0 0;
  color: var(--panel-fg-dim);
  font-size: calc(10 * var(--vpx));
  font-variant-numeric: tabular-nums;
}

.ops {
  display: flex;
  align-items: center;
  gap: calc(4 * var(--vpx));
  margin-top: calc(6 * var(--vpx));
}
</style>
