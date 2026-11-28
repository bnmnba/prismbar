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
  /** 柱体贴整块屏还是工作区：两个具名选项，不是布尔开关（ADR-018 §11） */
  | { kind: 'area'; label: string; note: string }
  | { kind: 'autostart'; label: string; note: string }
  | { kind: 'shot-hotkey'; label: string; note: string }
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
    name: '番茄钟',
    summary: '专注、短休、长休三段循环；护眼提醒按番茄钟的节奏触发',
    tab: true,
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
    tab: true,
    runPage: { kind: 'todo' },
    // 待办只有"用"没有"配"：没有可调的参数，就不给设置页
    settingsPage: null,
  },
  {
    id: 'clock',
    name: '计时',
    summary: '一件事一个周期；周期留空就是没有终点，不能上柱',
    tab: true,
    runPage: { kind: 'clock' },
    settingsPage: null,
  },
  {
    id: 'calc',
    name: '计算器',
    summary: '任意精度的加减乘除与嵌套括号；除不尽的会标明是四舍五入',
    tab: true,
    runPage: { kind: 'calc' },
    // 没有可配的参数：保留位数是固定的（ADR-014 §3），也没有要存的草稿
    settingsPage: null,
  },
  {
    id: 'tools',
    name: '工具箱',
    summary: '取色、截屏、录屏；点卡片就开，工具多了也放得下，不占柱',
    tab: true,
    runPage: { kind: 'tools' },
    // 工具没有可配的参数：色卡是固定的；截屏快捷键是壳级配置，在「应用设置」里改
    settingsPage: null,
  },
  {
    id: PREFS_MODULE_ID,
    name: '应用设置',
    summary: '虚拟像素、两个柱宽、开机启动；最外那条柱就是它',
    // 列表里恒沉底：它是壳自己的设置，不该被拖到功能模块中间
    listLast: true,
    tab: false,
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
          kind: 'area',
          label: '柱体贴边到',
          note: '整块屏：贴到屏幕外缘，即使那儿是任务栏，柱体也压在上面。工作区：让开任务栏，贴到工作区的外缘——拖动时也不会被拖到任务栏上。',
        },
        {
          kind: 'autostart',
          label: '开机启动',
          note: '登录 Windows 后自动打开彩虹柱。开发构建下不可用。',
        },
        {
          kind: 'shot-hotkey',
          label: '截屏快捷键',
          note: '屏上任何地方按这个组合都拉起框选截屏，不用先开面板。点「更改」后按下新的组合；组合里要有 Ctrl、Alt 或 Win 至少一个修饰键，「不使用」就不占任何组合。',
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
