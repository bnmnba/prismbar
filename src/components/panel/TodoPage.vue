<script setup lang="ts">
import { computed, nextTick, onMounted, onUnmounted, ref } from 'vue'
import { getTodoBoard, saveTodoBoard } from '../../services/todoService'
import type { TodoBoard, TodoItem } from '../../services/todoService'
import { newId } from '../../services/id'
import { formatMoment } from '../../services/format'
import { t } from '../../i18n'
import '../../styles/panel-page.css'

/**
 * 待办页（ADR-013）。
 *
 * 两条规矩决定了这一页的全部结构：
 * 1. **顺序就是优先级**——不存排序号，数组顺序即优先级；要提就按 ⇧ 置顶，
 *    新增一律加到末尾。两条路都只按一下，不需要拖拽。
 * 2. **完成不是删除**——移进历史，随时可以恢复。误点一次不该丢一条内容。
 */
const board = ref<TodoBoard>({ items: [], done: [] })
const draft = ref('')
const busy = ref(false)
const failed = ref<string | null>(null)
const editingId = ref<string | null>(null)
const editingText = ref('')
const historyOpen = ref(false)
const confirmingClear = ref(false)
const listEl = ref<HTMLUListElement | null>(null)

let clearTimer: number | null = null

const doneSorted = computed(() =>
  [...board.value.done].sort((left, right) => right.doneAt - left.doneAt),
)

/**
 * 一次写入 = 整份提交。Rust 返回归一化之后的整份，前端只渲染返回值：
 * 前端夹一遍就成了第二份真相（ADR-006 §1）。
 */
async function commit(next: TodoBoard) {
  if (busy.value) return
  busy.value = true
  failed.value = null

  try {
    board.value = await saveTodoBoard(next)
  } catch (error) {
    console.error('[prismbar] 保存待办失败', error)
    failed.value = typeof error === 'string' ? error : t('todo.saveFailed')
  } finally {
    busy.value = false
  }
}

async function addTodo() {
  const text = draft.value.trim()
  if (text === '' || busy.value) return

  draft.value = ''
  await commit({ ...board.value, items: [...board.value.items, { id: newId(), text }] })
  // 保存失败把字还回输入框：用户敲的内容不该因为一次写盘失败就没了
  if (failed.value !== null) draft.value = text
}

/** 完成 = 从待办挪进历史，带上完成时刻（本地时间的"今天"由显示层算）。 */
async function complete(id: string) {
  const item = board.value.items.find((entry) => entry.id === id)
  if (item === undefined || busy.value) return

  await commit({
    items: board.value.items.filter((entry) => entry.id !== id),
    done: [
      ...board.value.done,
      { id: item.id, text: item.text, doneAt: Math.floor(Date.now() / 1000) },
    ],
  })
}

async function pin(id: string) {
  const index = board.value.items.findIndex((entry) => entry.id === id)
  if (index <= 0 || busy.value) return

  const items = [...board.value.items]
  const [item] = items.splice(index, 1)
  items.unshift(item)
  await commit({ ...board.value, items })
}

async function remove(id: string) {
  if (busy.value) return
  await commit({
    ...board.value,
    items: board.value.items.filter((entry) => entry.id !== id),
  })
}

/** 点文字就地改：单行输入框，回车或失焦保存，Esc 取消。 */
function startEdit(item: TodoItem) {
  editingId.value = item.id
  editingText.value = item.text

  void nextTick(() => {
    const input = listEl.value?.querySelector<HTMLInputElement>('input.pg-edit')
    input?.focus()
    input?.select()
  })
}

async function commitEdit(item: TodoItem) {
  if (editingId.value !== item.id) return

  const text = editingText.value.trim()
  editingId.value = null
  // 清空等于取消：待办不能是空的，删除有它自己的按钮
  if (text === '' || text === item.text) return

  await commit({
    ...board.value,
    items: board.value.items.map((entry) => (entry.id === item.id ? { ...entry, text } : entry)),
  })
}

function cancelEdit() {
  editingId.value = null
}

/** 恢复回到**末尾**：它在待办里已经不算第一优先了，回到顶部等于替用户做了决定。 */
async function restore(id: string) {
  const item = board.value.done.find((entry) => entry.id === id)
  if (item === undefined || busy.value) return

  await commit({
    items: [...board.value.items, { id: item.id, text: item.text }],
    done: board.value.done.filter((entry) => entry.id !== id),
  })
}

async function dropDone(id: string) {
  if (busy.value) return
  await commit({
    ...board.value,
    done: board.value.done.filter((entry) => entry.id !== id),
  })
}

/** 清空历史要按两下：这里没有原生 confirm（它会挡住整个 WebView 的消息循环）。 */
async function clearDone() {
  if (busy.value) return

  if (!confirmingClear.value) {
    confirmingClear.value = true
    clearTimer = window.setTimeout(() => {
      confirmingClear.value = false
    }, 3000)
    return
  }

  if (clearTimer !== null) window.clearTimeout(clearTimer)
  confirmingClear.value = false
  await commit({ ...board.value, done: [] })
}

onMounted(async () => {
  try {
    board.value = await getTodoBoard()
  } catch (error) {
    console.error('[prismbar] 读取待办失败', error)
    failed.value = t('todo.loadFailed')
  }
})

onUnmounted(() => {
  if (clearTimer !== null) window.clearTimeout(clearTimer)
})
</script>

<template>
  <div class="todo-page">
    <div class="add">
      <input
        v-model="draft"
        class="pg-field"
        type="text"
        :placeholder="t('todo.placeholder')"
        :disabled="busy"
        @keydown.enter.prevent="addTodo"
      />
      <button class="pg-btn" type="button" :disabled="busy || draft.trim() === ''" @click="addTodo">
        {{ t('todo.add') }}
      </button>
    </div>
    <p class="pg-note">{{ t('todo.note') }}</p>

    <p v-if="failed !== null" class="pg-note is-error">{{ failed }}</p>

    <ul ref="listEl" class="list">
      <li v-for="(item, index) in board.items" :key="item.id" class="pg-row">
        <button
          class="pg-icon"
          type="button"
          :title="t('todo.pin')"
          :disabled="busy || index === 0"
          @click="pin(item.id)"
        >
          ⇧
        </button>

        <input
          v-if="editingId === item.id"
          v-model="editingText"
          class="pg-field pg-edit"
          type="text"
          :disabled="busy"
          @blur="commitEdit(item)"
          @keydown.enter.prevent="commitEdit(item)"
          @keydown.esc.prevent="cancelEdit"
        />
        <span v-else class="text" :title="t('todo.edit')" @click="startEdit(item)">
          {{ item.text }}
        </span>

        <button class="pg-icon" type="button" :title="t('todo.done')" @click="complete(item.id)">
          ✓
        </button>
        <button
          class="pg-icon is-danger"
          type="button"
          :title="t('todo.remove')"
          @click="remove(item.id)"
        >
          ✕
        </button>
      </li>
    </ul>
    <p v-if="board.items.length === 0" class="pg-empty">{{ t('todo.empty') }}</p>

    <div class="history">
      <button class="pg-btn is-ghost" type="button" @click="historyOpen = !historyOpen">
        {{ t('todo.history', { n: board.done.length }) }} {{ historyOpen ? '▾' : '▸' }}
      </button>

      <template v-if="historyOpen">
        <p v-if="board.done.length === 0" class="pg-note">{{ t('todo.historyEmpty') }}</p>
        <ul v-else class="list">
          <li v-for="item in doneSorted" :key="item.id" class="pg-row is-done">
            <span class="text">{{ item.text }}</span>
            <span class="stamp">{{ formatMoment(item.doneAt) }}</span>
            <button class="pg-icon" type="button" :title="t('todo.restore')" @click="restore(item.id)">
              ↩
            </button>
            <button
              class="pg-icon is-danger"
              type="button"
              :title="t('todo.dropDone')"
              @click="dropDone(item.id)"
            >
              ✕
            </button>
          </li>
        </ul>
        <button
          v-if="board.done.length > 0"
          class="pg-btn is-ghost clear"
          type="button"
          :disabled="busy"
          @click="clearDone"
        >
          {{ confirmingClear ? t('todo.clearConfirm') : t('todo.clear') }}
        </button>
      </template>
    </div>
  </div>
</template>

<style scoped>
.add {
  display: flex;
  align-items: center;
  gap: calc(6 * var(--vpx));
}

.list {
  margin: calc(8 * var(--vpx)) 0 0;
  padding: 0;
  list-style: none;
}

.list > li:last-child {
  border-bottom: 1px solid var(--panel-line);
}

.text {
  flex: 1 1 auto;
  min-width: 0;
  overflow: hidden;
  cursor: text;
  /* 长内容折行而不是横向截断：待办的第一价值是"看得全" */
  overflow-wrap: anywhere;
}

.pg-edit {
  flex: 1 1 auto;
}

/* 待办会折行：⇧ / ✓ / ✕ 对齐首行，而不是跟着整段文字垂直居中（那样三个图标会飘到中间） */
.list .pg-row {
  align-items: flex-start;
}

.pg-row.is-done .text {
  color: var(--panel-fg-dim);
  text-decoration: line-through;
  cursor: default;
}

.stamp {
  flex: 0 0 auto;
  color: var(--panel-fg-dim);
  font-size: var(--font-meta);
  font-variant-numeric: tabular-nums;
}

.history {
  margin-top: calc(14 * var(--vpx));
}

.clear {
  margin-top: calc(6 * var(--vpx));
  width: 100%;
}
</style>
