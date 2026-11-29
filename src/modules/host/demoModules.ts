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
import type { ConfigValues } from '../../services/timerService'

/**
 * 应用设置：唯一由模块系统承载壳自身的模块（ADR-002 §2.5）。
 *
 * 它没有运行页、不在切换条上，那条柱恒沉底并承担**兜底**职责——
 * 吃掉屏幕边缘画不出来的几个像素（ADR-003 §2.4.2）。
 *
 * 这一张表里**没有一个句子，只有键**（ADR-020 §3.1）：表在模块加载时求值一次，
 * 存句子的话切语言不会跟着变。渲染方（`PanelView`）负责 `t()`。
 */
export const PREFS_MODULE_ID = 'prefs'

/**
 * 设置页里的一项。宿主只认 `kind`，不认识具体模块——
 * 度量类走 `ui_*` 命令、启动项走 `app_*` 命令、模块配置走它自己声明的那对函数。
 */
export type SettingItem =
  | { kind: 'text'; labelKey: string; value: string }
  | { kind: 'readonly'; labelKey: string; noteKey: string }
  | { kind: 'scale'; labelKey: string; min: number; max: number; step: number; noteKey: string }
  | { kind: 'tick-width'; labelKey: string; min: number; max: number; noteKey: string }
  | { kind: 'guard-width'; labelKey: string; min: number; max: number; noteKey: string }
  /** 柱体贴整块屏还是工作区：两个具名选项，不是布尔开关（ADR-018 §11） */
  | { kind: 'area'; labelKey: string; noteKey: string }
  | { kind: 'autostart'; labelKey: string; noteKey: string }
  | { kind: 'shot-hotkey'; labelKey: string; noteKey: string }
  | { kind: 'version'; labelKey: string }
  /** 界面语言：两个具名选项（中文 / English），值落在 `app.lang`（ADR-020 §2） */
  | { kind: 'lang'; labelKey: string; noteKey: string }
  /** 时长：界面编辑分钟，存储是秒（ADR-004 §4） */
  | { kind: 'minutes'; labelKey: string; key: string; noteKey: string | null }
  /** 整数个 */
  | { kind: 'count'; labelKey: string; key: string; noteKey: string | null }
  /** 秒：**不换算成分钟**（遮屏只有几十秒，编辑分钟会变成 0） */
  | { kind: 'seconds'; labelKey: string; key: string; noteKey: string | null }
  /** 布尔开关：写回 `true` / `false` */
  | { kind: 'toggle'; labelKey: string; key: string; noteKey: string | null }
  /**
   * 一句话里嵌几个可编辑数字：`templateKey` 指的那句话里的 `{0}` `{1}` 依次对应 `fields`。
   * 护眼提醒就是这种——「每 {0} 个番茄钟结束、进入休息时，遮挡屏幕并提醒看远处 20 秒」，
   * 数字可改、句子不动，文案才不会与实际调度脱钩。占位符可以只有一个。
   */
  | { kind: 'inline'; labelKey: string; templateKey: string; fields: string[]; noteKey: string | null }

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
  noteKey: string | null
}

export interface ModuleEntry {
  id: string
  nameKey: string
  /** 面板列表里的一行说明。**不写具体分钟数**——那些值用户能改，写死就会自相矛盾 */
  summaryKey: string
  /**
   * 在「我的」列表里钉死末位：不可拖、不可被越过（ADR-002 §2.4 约束表）。
   *
   * **柱体不读它**：柱有哪些、多宽、什么顺序，全由 Rust 的 `bar::BAR_MODULES` 决定
   * （ADR-018 §8）。这一位只剩"面板列表怎么排"这一个用途。
   */
  listLast?: boolean
  /** 切换条上有没有入口。`false` 要求同时没有运行页 */
  tab: boolean
  /**
   * 运行页；`null` = 模块没有运行页。进运行页的入口是切换条——柱体点击不进页
   * （ADR-002 §2.3 规则 3，2026-11-28 修订）。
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
 * **这里的顺序是面板的两处顺序**：切换条与「我的」列表在用户没排过序时的初始顺序。
 * 柱体的排列**不在这里**——它由 Rust 的 `bar::BAR_MODULES` 给出（ADR-018 §8），
 * 两边只共享"哪些模块有柱"这一件事，且那几位的**相对顺序必须一致**。
 *
 * **不是每个模块都有柱**：待办、计算器、工具箱都没有柱——它们没有"比例"，
 * 而柱体只表达比例（ADR-013 §2、ADR-014 §2、ADR-015 §2）。
 * 护眼是番茄钟的附带功能与设置，不是第二个模块——它在番茄钟的设置页里，没有自己的柱。
 */
export const MODULES: ModuleEntry[] = [
  {
    id: 'timer',
    nameKey: 'module.timer.name',
    summaryKey: 'module.timer.summary',
    tab: true,
    runPage: { kind: 'timer' },
    settingsPage: {
      items: [
        { kind: 'minutes', labelKey: 'timer.focus.label', key: 'focusSeconds', noteKey: 'timer.focus.note' },
        {
          kind: 'minutes',
          labelKey: 'timer.shortBreak.label',
          key: 'shortBreakSeconds',
          noteKey: 'timer.shortBreak.note',
        },
        {
          kind: 'count',
          labelKey: 'timer.longBreakEvery.label',
          key: 'longBreakInterval',
          noteKey: 'timer.longBreakEvery.note',
        },
        {
          kind: 'minutes',
          labelKey: 'timer.longBreak.label',
          key: 'longBreakSeconds',
          noteKey: 'timer.longBreak.note',
        },
        {
          kind: 'toggle',
          labelKey: 'timer.autoStart.label',
          key: 'autoStartFocus',
          noteKey: 'timer.autoStart.note',
        },
        {
          kind: 'inline',
          labelKey: 'timer.eye.label',
          // 句子说的是**意义**（抬头看远处），秒数是**可配的倒计时**：20 秒只是 20-20-20
          // 的建议值，写死它等于替用户定了他要休息多久。
          templateKey: 'timer.eye.template',
          fields: ['eyeReminderEveryRounds', 'eyeMaskSeconds'],
          noteKey: 'timer.eye.note',
        },
        {
          kind: 'toggle',
          labelKey: 'timer.maskUnlockable.label',
          key: 'eyeMaskUnlockable',
          noteKey: 'timer.maskUnlockable.note',
        },
        {
          kind: 'seconds',
          labelKey: 'timer.maskUnlockAfter.label',
          key: 'eyeMaskUnlockAfterSeconds',
          noteKey: 'timer.maskUnlockAfter.note',
        },
      ],
      config: { load: getTimerConfig, save: updateTimerConfig },
      noteKey: 'timer.pageNote',
    },
  },
  {
    id: 'todo',
    nameKey: 'module.todo.name',
    summaryKey: 'module.todo.summary',
    tab: true,
    runPage: { kind: 'todo' },
    // 待办只有"用"没有"配"：没有可调的参数，就不给设置页
    settingsPage: null,
  },
  {
    id: 'clock',
    nameKey: 'module.clock.name',
    summaryKey: 'module.clock.summary',
    tab: true,
    runPage: { kind: 'clock' },
    settingsPage: null,
  },
  {
    id: 'calc',
    nameKey: 'module.calc.name',
    summaryKey: 'module.calc.summary',
    tab: true,
    runPage: { kind: 'calc' },
    // 没有可配的参数：保留位数是固定的（ADR-014 §3），也没有要存的草稿
    settingsPage: null,
  },
  {
    id: 'tools',
    nameKey: 'module.tools.name',
    summaryKey: 'module.tools.summary',
    tab: true,
    runPage: { kind: 'tools' },
    // 工具没有可配的参数：色卡是固定的；截屏快捷键是壳级配置，在「应用设置」里改
    settingsPage: null,
  },
  {
    id: PREFS_MODULE_ID,
    nameKey: 'module.prefs.name',
    summaryKey: 'module.prefs.summary',
    // 列表里恒沉底：它是壳自己的设置，不该被拖到功能模块中间
    listLast: true,
    tab: false,
    // 没有运行页：点那条柱只是打开面板（停在上次的页面），本页从「我的」进（ADR-002 §2.3）
    runPage: null,
    settingsPage: {
      items: [
        {
          kind: 'scale',
          labelKey: 'prefs.scale.label',
          min: UI_SCALE_MIN,
          max: UI_SCALE_MAX,
          step: UI_SCALE_STEP,
          noteKey: 'prefs.scale.note',
        },
        {
          kind: 'tick-width',
          labelKey: 'prefs.tick.label',
          min: TICK_WIDTH_MIN,
          max: TICK_WIDTH_MAX,
          noteKey: 'prefs.tick.note',
        },
        {
          kind: 'guard-width',
          labelKey: 'prefs.guard.label',
          min: GUARD_WIDTH_MIN,
          max: GUARD_WIDTH_MAX,
          noteKey: 'prefs.guard.note',
        },
        { kind: 'area', labelKey: 'prefs.area.label', noteKey: 'prefs.area.note' },
        { kind: 'autostart', labelKey: 'prefs.autostart.label', noteKey: 'prefs.autostart.note' },
        { kind: 'shot-hotkey', labelKey: 'prefs.hotkey.label', noteKey: 'prefs.hotkey.note' },
        { kind: 'readonly', labelKey: 'prefs.topmost.label', noteKey: 'prefs.topmost.note' },
        // 通用组：换一次就不再动的东西放最后，排在「关于」之前（ADR-002 §2.5）
        { kind: 'lang', labelKey: 'panel.language.label', noteKey: 'panel.language.note' },
        { kind: 'version', labelKey: 'prefs.version.label' },
      ],
      config: null,
      noteKey: 'prefs.pageNote',
    },
  },
]

/**
 * 切换条上的模块，**按声明序**。面板渲染时按用户的 `modules.order` 重排
 * （ADR-002 §2.3 规则 1）；这里留的是"从没排过序"时的形状，也是新模块的落点。
 */
export const TAB_MODULES: ModuleEntry[] = MODULES.filter((module) => module.tab)
