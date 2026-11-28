import type { BarColumn, BarSpec } from '../../types/bar'
import {
  GUARD_WIDTH_MAX,
  GUARD_WIDTH_MIN,
  TICK_WIDTH_MAX,
  TICK_WIDTH_MIN,
  UI_SCALE_MAX,
  UI_SCALE_MIN,
  UI_SCALE_STEP,
} from '../../services/uiService'
import { getTimerConfig, updateTimerConfig } from '../../services/timerService'
import type { ConfigValues, TimerView } from '../../services/timerService'
import { clampColumns, idleSpec } from './barSpec'

/**
 * 应用设置：唯一由模块系统承载壳自身的模块（ADR-002 §2.5）。
 *
 * 它没有运行页、不在切换条上，那条柱恒沉底并承担**兜底**职责——
 * 吃掉屏幕边缘画不出来的几个像素（ADR-003 §2.4.2）。
 */
export const PREFS_MODULE_ID = 'prefs'

/**
 * 设置页里的一项。宿主只认 `kind`，不认识具体模块——
 * 度量类走 `ui_*` 命令、启动项走 `app_*` 命令、模块配置走它自己声明的那对函数。
 */
export type SettingItem =
  | { kind: 'text'; label: string; value: string }
  | { kind: 'readonly'; label: string; note: string }
  | { kind: 'scale'; label: string; min: number; max: number; step: number; note: string }
  | { kind: 'tick-width'; label: string; min: number; max: number; note: string }
  | { kind: 'guard-width'; label: string; min: number; max: number; note: string }
  | { kind: 'autostart'; label: string; note: string }
  | { kind: 'version'; label: string }
  /** 时长：界面编辑分钟，存储是秒（ADR-004 §4） */
  | { kind: 'minutes'; label: string; key: string; note: string | null }
  /** 整数个 */
  | { kind: 'count'; label: string; key: string; note: string | null }
  /** 秒：**不换算成分钟**（遮屏只有几十秒，编辑分钟会变成 0） */
  | { kind: 'seconds'; label: string; key: string; note: string | null }
  /** 布尔开关：写回 `true` / `false` */
  | { kind: 'toggle'; label: string; key: string; note: string | null }
  /**
   * 一句话里嵌几个可编辑数字：`template` 里的 `{0}` `{1}` 依次对应 `fields`。
   * 护眼提醒就是这种——「每 {0} 个番茄钟结束、进入休息时，遮挡屏幕并提醒看远处 20 秒」，
   * 数字可改、句子不动，文案才不会与实际调度脱钩。占位符可以只有一个。
   */
  | { kind: 'inline'; label: string; template: string; fields: string[]; note: string | null }

/**
 * 模块配置的读写。宿主持有的只是"一份字典 + 两个函数"：
 * 不认识字段名、不夹取范围——范围的唯一权威在 Rust（ADR-004 §4）。
 */
export interface ModuleConfig {
  load: () => Promise<ConfigValues>
  save: (next: ConfigValues) => Promise<ConfigValues>
}

export interface ModuleSettingsPage {
  items: SettingItem[]
  /** `null` = 这一页没有可改的模块配置（应用设置那页走各自的 `ui_*` / `app_*`） */
  config: ModuleConfig | null
  note: string | null
}

export interface ModuleEntry {
  id: string
  name: string
  /** 面板列表里的一行说明。**不写具体分钟数**——那些值用户能改，写死就会自相矛盾 */
  summary: string
  /**
   * 柱的声明：`renders` 有没有柱；`pin: 'last'` 表示生效位置永远沉底；
   * `source` 说明运行时数据从哪来——宿主只认这个类型，不认模块 id（铁律 17）。
   *
   * `source: 'clock'` 的柱**可能不存在**：计时要有一条条目被选为「上柱」才有比例可画，
   * 没有那条柱时 `buildColumns` 直接不产出它（ADR-013 §3）。
   */
  bar: { renders: boolean; width: number; pin: 'last' | null; source: 'timer' | 'clock' | 'static' }
  /** 切换条上有没有入口。`false` 要求同时没有运行页 */
  tab: boolean
  spec: BarSpec
  /**
   * 运行页；`null` = 模块没有运行页，点击柱条落到设置页。
   *
   * `kind` 说明要哪一种页面；宿主只认它，不认模块 id（铁律 17）。
   */
  runPage: { kind: 'timer' | 'todo' | 'clock' | 'calc' | 'tools' } | null
  /** 设置页；`null` = 模块没有设置页，「我的」里那一行就没有 `›` */
  settingsPage: ModuleSettingsPage | null
}

/**
 * 内置模块注册表（ADR-002）。加功能 = 在这里加一条。
 *
 * **这里的顺序是柱的排列顺序**（由屏幕内侧向屏幕边缘），也是切换条与「我的」列表
 * 在用户没排过序时的初始顺序。用户拖出来的顺序只覆盖后两处，柱体恒按声明序
 * （ADR-002 §2.4）——两者解耦是刻意的：把某模块拖到第五位不该让它的柱消失。
 *
 * **不是每个模块都有柱**：待办、计算器、工具箱都没有柱——它们没有"比例"，
 * 而柱体只表达比例（ADR-013 §2、ADR-014 §2、ADR-015 §2）。
 * 护眼是番茄钟的附带功能与设置，不是第二个模块——它在番茄钟的设置页里，没有自己的柱。
 */
export const MODULES: ModuleEntry[] = [
  {
    id: 'timer',
    name: '番茄钟',
    summary: '专注、短休、长休三段循环；护眼提醒按番茄钟的节奏触发',
    bar: { renders: true, width: 3, pin: null, source: 'timer' },
    tab: true,
    // 静态部分：颜色与图层。进度 / 阶段 / 暂停由 `bar.source: 'timer'` 在运行时覆盖
    spec: {
      version: 2,
      module: 'timer',
      fill: { value: 0, color: 'phase' },
      layers: [],
      phase: 'focus',
      paused: false,
      revision: 0,
    },
    runPage: { kind: 'timer' },
    settingsPage: {
      items: [
        { kind: 'minutes', label: '专注', key: 'focusSeconds', note: '1–120 分钟。' },
        { kind: 'minutes', label: '短休', key: 'shortBreakSeconds', note: '1–120 分钟。' },
        {
          kind: 'count',
          label: '每几个番茄长休',
          key: 'longBreakInterval',
          note: '完整走完这么多个专注才进一次长休（1–12）。跳过的不计。',
        },
        { kind: 'minutes', label: '长休', key: 'longBreakSeconds', note: '1–120 分钟。' },
        {
          kind: 'toggle',
          label: '休息后自动开始下一轮',
          key: 'autoStartFocus',
          note: '关掉：休息走完就停住，下一个番茄等你按开始。开着：一环接一环。专注结束进休息不受影响。',
        },
        {
          kind: 'inline',
          label: '护眼提醒',
          // 句子说的是**意义**（抬头看远处），秒数是**可配的倒计时**：20 秒只是 20-20-20
          // 的建议值，写死它等于替用户定了他要休息多久。
          template: '每 {0} 个番茄结束、进休息时遮屏，抬头看远处 {1} 秒',
          fields: ['eyeReminderEveryRounds', 'eyeMaskSeconds'],
          note: '「看远处 20 秒」是 20-20-20 的用眼建议；第二个数是遮屏的实际时长，3–120 秒都能改。第一个数填 0 就不遮屏。专注走完、进入休息那一刻触发，跳过与提前结束都不算。',
        },
        {
          kind: 'toggle',
          label: '遮屏可提前结束',
          key: 'eyeMaskUnlockable',
          note: '关掉之后只能等时间到，遮屏自己消失。',
        },
        {
          kind: 'seconds',
          label: '多久后可提前结束',
          key: 'eyeMaskUnlockAfterSeconds',
          note: '遮屏出现后等这么久，「提前结束」才可以点；0 表示一出现就能点。',
        },
      ],
      config: { load: getTimerConfig, save: updateTimerConfig },
      note: '改这里只影响下一次开始，不打断正在走的那一段。声音、延后随 M4 接。',
    },
  },
  {
    id: 'todo',
    name: '待办',
    summary: '顺序就是优先级；完成的挪进历史，随时能恢复',
    // 不占柱：待办没有"已过占比"这种量，柱体画不出它（ADR-013 §2）。宽度因此用不到
    bar: { renders: false, width: 3, pin: null, source: 'static' },
    tab: true,
    spec: idleSpec('todo'),
    runPage: { kind: 'todo' },
    // 待办只有"用"没有"配"：没有可调的参数，就不给设置页
    settingsPage: null,
  },
  {
    id: 'clock',
    name: '计时',
    summary: '一件事一个周期；周期留空就是没有终点，不能上柱',
    bar: { renders: true, width: 3, pin: null, source: 'clock' },
    tab: true,
    // 静态部分只有形状与色源；填充比例与 revision 由 `bar.source: 'clock'` 在运行时给
    spec: {
      version: 2,
      module: 'clock',
      fill: { value: 0, color: 'deadline' },
      layers: [],
      phase: 'focus',
      paused: false,
      revision: 0,
    },
    runPage: { kind: 'clock' },
    settingsPage: null,
  },
  {
    id: 'calc',
    name: '计算器',
    summary: '任意精度的加减乘除与嵌套括号；除不尽的会标明是四舍五入',
    // 不占柱：柱体只表达一个比例，计算器没有"进度"可画（ADR-014 §2）
    bar: { renders: false, width: 3, pin: null, source: 'static' },
    tab: true,
    spec: idleSpec('calc'),
    runPage: { kind: 'calc' },
    // 没有可配的参数：保留位数是固定的（ADR-014 §3），也没有要存的草稿
    settingsPage: null,
  },
  {
    id: 'tools',
    name: '工具箱',
    summary: '取色、截屏各开一个窗口；工具多了也放得下，不占柱',
    // 不占柱：工具没有比例可画，与待办、计算器同一条理由（ADR-015 §2）
    bar: { renders: false, width: 3, pin: null, source: 'static' },
    tab: true,
    spec: idleSpec('tools'),
    runPage: { kind: 'tools' },
    // 工具没有可配的参数：色卡是固定的，截屏的去向也是固定的
    settingsPage: null,
  },
  {
    id: PREFS_MODULE_ID,
    name: '应用设置',
    summary: '虚拟像素、两个柱宽、开机启动；最外那条柱就是它',
    // 宽度由 `bar.guardWidth` 决定，这里只是还没有度量值时的初值
    bar: { renders: true, width: 2, pin: 'last', source: 'static' },
    tab: false,
    spec: idleSpec(PREFS_MODULE_ID),
    // 没有运行页：点那条柱只是打开面板（停在上次的页面），本页从「我的」进（ADR-002 §2.3）
    runPage: null,
    settingsPage: {
      items: [
        {
          kind: 'scale',
          label: '虚拟像素',
          min: UI_SCALE_MIN,
          max: UI_SCALE_MAX,
          step: UI_SCALE_STEP,
          note: '整个界面的密度。柱体与面板的间距、字号都按它换算；面板不跟着缩小，只跟着放大。',
        },
        {
          kind: 'tick-width',
          label: '起止刻度宽度',
          min: TICK_WIDTH_MIN,
          max: TICK_WIDTH_MAX,
          note: '柱条两端「0 与满」那两条刻度的厚度，不改变窗口尺寸。',
        },
        {
          kind: 'guard-width',
          label: '兜底柱宽度',
          min: GUARD_WIDTH_MIN,
          max: GUARD_WIDTH_MAX,
          note: '它就是这条柱自己。调到内容柱完整可见为止——它吃掉的是屏幕边缘被遮住的像素；每条边各记一个值。设为 0 则这条柱不显示，本页仍从「我的 → 应用设置」进。',
        },
        {
          kind: 'autostart',
          label: '开机启动',
          note: '登录 Windows 后自动打开彩虹柱。开发构建下不可用。',
        },
        {
          kind: 'readonly',
          label: '始终在最上层',
          note: '柱体不会被普通窗口盖住；独占全屏程序与 UAC 界面下系统不允许任何窗口覆盖，这是 Windows 的限制。',
        },
        { kind: 'version', label: '版本' },
      ],
      config: null,
      note: '这一页只管壳自己的表现。装了什么模块去「我的」，退出也在那一页底部。',
    },
  },
]

/**
 * 切换条上的模块，**按声明序**。面板渲染时按用户的 `modules.order` 重排
 * （ADR-002 §2.3 规则 1）；这里留的是"从没排过序"时的形状，也是新模块的落点。
 */
export const TAB_MODULES: ModuleEntry[] = MODULES.filter((module) => module.tab)

/**
 * 柱体要用的计时数据：一条上柱条目 + 它此刻的已过占比。
 *
 * `null` 表示**没有任何条目上柱**——那时计时那条柱根本不存在，
 * 而不是一条空柱（ADR-013 §3）。
 */
export interface ClockBar {
  fill: number
  /** 已过目标时刻：柱体满格并转红（ADR-013 §3.5） */
  overdue: boolean
  /** 单调递增，用来让 spec 变化可被识别；取当前秒 */
  revision: number
}

/**
 * 由模块顺序 + 兜底柱宽度拼出柱布局。
 *
 * 顺序 = 面板里的顺序；`bar.pin: "last"` 的模块沉到最外。
 * 兜底柱的宽度是它自己的设置项，**与起止刻度宽度无关**（ADR-003 §2.4.2）。
 */
export function buildColumns(
  modules: ModuleEntry[],
  guardWidth: number,
  timer: TimerView | null = null,
  clock: ClockBar | null = null,
): BarColumn[] {
  const content: BarColumn[] = []

  for (const module of modules) {
    if (!module.bar.renders || module.bar.pin === 'last') continue
    const spec = runtimeSpec(module, timer, clock)
    // `null` = 这条柱此刻不该存在（计时没有上柱条目），不是"spec 还没准备好"
    if (spec === null) continue
    content.push({ width: module.bar.width, spec })
  }

  const pinned = modules
    .filter((module) => module.bar.renders && module.bar.pin === 'last')
    .map((module) => ({ width: guardWidth, spec: idleSpec(module.id) }))

  return clampColumns([...content, ...pinned])
}

/**
 * 柱的 spec = 模块声明的静态部分（颜色、图层）+ 运行时数据（进度、阶段、暂停）。
 *
 * `bar.source` 说明这条柱的数据从哪来：宿主只认这个类型，**不认模块 id**
 * （AGENTS 铁律 17）。`source: 'static'` 的柱用模块自己声明的那份 spec
 * （比如兜底柱恒满格）；`source: 'clock'` 在没有上柱条目时返回 `null`。
 */
function runtimeSpec(
  module: ModuleEntry,
  timer: TimerView | null,
  clock: ClockBar | null,
): BarSpec | null {
  if (module.bar.source === 'timer') {
    if (timer === null) return module.spec

    return {
      ...module.spec,
      fill: { value: timer.fill, color: 'phase' },
      phase: timer.phase,
      paused: timer.status === 'paused',
      // 未开始与暂停都不在跑，按一下就接着走：起点刻度画成三角（ADR-003 §2.2）
      startable: timer.status !== 'running',
      revision: timer.elapsedSeconds,
    }
  }

  if (module.bar.source === 'clock') {
    if (clock === null) return null

    return {
      ...module.spec,
      // 超限换红；没超限仍是计时柱自己的蓝（ADR-013 §3.5）
      fill: { value: clock.fill, color: clock.overdue ? 'overdue' : 'deadline' },
      // 计时没有阶段：`phase` 保留字段形状，颜色由 `fill.color` 决定
      phase: 'focus',
      paused: false,
      revision: clock.revision,
    }
  }

  return module.spec
}
