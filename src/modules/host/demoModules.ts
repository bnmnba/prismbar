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
import { clampColumns, idleSpec } from './barSpec'

/**
 * 应用设置：唯一由模块系统承载壳自身的模块（ADR-002 §2.12）。
 *
 * 它没有运行页、不在切换条上，那条柱恒沉底并承担**兜底**职责——
 * 吃掉屏幕边缘画不出来的几个像素（ADR-003 §2.4.2）。
 */
export const PREFS_MODULE_ID = 'prefs'

/**
 * 设置页里的一项。宿主只认 `kind`，不认识具体模块——
 * 度量类走 `ui_*` 命令、启动项走 `app_*` 命令，都是宿主自己的能力。
 */
export type SettingItem =
  | { kind: 'text'; label: string; value: string }
  | { kind: 'readonly'; label: string; note: string }
  | { kind: 'scale'; label: string; min: number; max: number; step: number; note: string }
  | { kind: 'tick-width'; label: string; min: number; max: number; note: string }
  | { kind: 'guard-width'; label: string; min: number; max: number; note: string }
  | { kind: 'autostart'; label: string; note: string }
  | { kind: 'version'; label: string }

export interface ModuleEntry {
  id: string
  name: string
  /** 面板列表里的一行说明 */
  summary: string
  /** 清单 `removable`：内置模块为 false（可隐藏、可排序，不可删除） */
  removable: boolean
  /** 清单 `bar`：`renders` 有没有柱；`pin: 'last'` 表示生效位置永远沉底 */
  bar: { renders: boolean; width: number; pin: 'last' | null }
  /** 清单 `panel.tab`：切换条上有没有入口。`false` 要求同时没有运行页 */
  tab: boolean
  spec: BarSpec
  /** 运行页；`null` = 作者没做，点击柱条落到设置页 */
  runPage: { note: string | null } | null
  /** 设置页；`null` = 作者没做，「我的」里那一行就没有 `›` */
  settingsPage: { items: SettingItem[]; note: string | null } | null
}

/**
 * 内置模块的**样本数据**：M1.5 接上模块清单后这里整块换成注册表。
 *
 * 一个模块一条柱（AGENTS 铁律 14）。护眼是番茄钟的附带功能与设置，
 * 不是第二个模块——它在番茄钟的设置页里，没有自己的柱。
 */
export const MODULES: ModuleEntry[] = [
  {
    id: 'timer',
    name: '番茄钟',
    summary: '专注 25 分钟，短休 5 分钟；护眼提醒是它的一项设置',
    removable: false,
    bar: { renders: true, width: 3, pin: null },
    tab: true,
    spec: {
      version: 2,
      module: 'timer',
      fill: { value: 0.38, color: 'phase' },
      layers: [],
      phase: 'focus',
      paused: false,
      revision: 1,
    },
    runPage: { note: null },
    settingsPage: {
      items: [
        { kind: 'text', label: '专注', value: '25 分钟' },
        { kind: 'text', label: '短休', value: '5 分钟' },
        { kind: 'text', label: '长休', value: '15 分钟' },
        { kind: 'text', label: '护眼提醒', value: '每 20 分钟，看远处 20 秒' },
      ],
      note: '护眼是番茄钟的附带功能，跟着它一起开关；这些值在计时核心（M2）落地后可以改。',
    },
  },
  {
    id: PREFS_MODULE_ID,
    name: '应用设置',
    summary: '虚拟像素、两个柱宽、开机启动；最外那条柱就是它',
    removable: false,
    // 宽度由 `bar.guardWidth` 决定，这里只是还没有度量值时的初值
    bar: { renders: true, width: 2, pin: 'last' },
    tab: false,
    spec: idleSpec(PREFS_MODULE_ID),
    // 没有运行页：点它那条柱落到这一页（ADR-002 §2.10 规则 4）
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
          note: '柱条两端"0 与满"那两条刻度的厚度，不改变窗口尺寸。',
        },
        {
          kind: 'guard-width',
          label: '兜底柱宽度',
          min: GUARD_WIDTH_MIN,
          max: GUARD_WIDTH_MAX,
          note: '它就是这条柱自己。调到内容柱完整可见为止——它吃掉的是屏幕边缘被遮住的像素；每条边各记一个值。',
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
      note: '这一页只管壳自己的表现。装了什么模块去「我的」，退出也在那一页底部。',
    },
  },
]

/** 切换条上的模块。应用设置 `panel.tab: false`，只出现在「我的」的列表里。 */
export const TAB_MODULES: ModuleEntry[] = MODULES.filter((module) => module.tab)

/**
 * 由模块顺序 + 兜底柱宽度拼出柱布局。
 *
 * 顺序 = 面板里的顺序；`bar.pin: "last"` 的模块沉到最外。
 * 兜底柱的宽度是它自己的设置项，**与起止刻度宽度无关**（ADR-003 §2.4.2）。
 */
export function buildColumns(modules: ModuleEntry[], guardWidth: number): BarColumn[] {
  const content = modules
    .filter((module) => module.bar.renders && module.bar.pin !== 'last')
    .map((module) => ({ width: module.bar.width, spec: module.spec }))

  const pinned = modules
    .filter((module) => module.bar.renders && module.bar.pin === 'last')
    .map((module) => ({ width: guardWidth, spec: idleSpec(module.id) }))

  return clampColumns([...content, ...pinned])
}
