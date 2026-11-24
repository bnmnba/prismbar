import type { BarColumn, BarEdgeStrip, BarLayer, BarSpec } from '../../types/bar'

/** 单条柱宽度区间（vpx，ADR-011 §2.5），与 Rust `models::layout` 同一口径。 */
export const BAR_WIDTH_MIN = 2
export const BAR_WIDTH_MAX = 12
/** 没有模块占柱时的占位宽度（vpx），与 Rust `DEFAULT_BAR_WIDTH` 一致。 */
export const BAR_WIDTH_DEFAULT = 3
/** 内容柱最多 4 条；兜底柱恒占最后一条，合计上限 5（ADR-003 §2.4）。 */
export const MAX_COLUMNS = 5

const STRIP_WIDTH_DEFAULT = 1
const STRIP_WIDTH_MAX = 2

/** 填充色键：暂停优先于一切，`idle` 表示这条柱没有阶段，`deadline` / `overdue` 是计时柱。 */
export type BarTone =
  | 'focus'
  | 'short_break'
  | 'long_break'
  | 'paused'
  | 'idle'
  | 'deadline'
  | 'overdue'

function clamp01(value: number): number {
  if (!Number.isFinite(value)) return 0
  return Math.min(1, Math.max(0, value))
}

function normalizeLayer(raw: BarLayer): BarEdgeStrip | null {
  // 未知 type 一律忽略：新版本模块在旧宿主上应降级而不是崩掉（ADR-003 §2.5）
  if (raw.type !== 'edge-strip') return null

  const width = Number.isFinite(raw.width)
    ? Math.min(STRIP_WIDTH_MAX, Math.max(1, raw.width ?? 0))
    : STRIP_WIDTH_DEFAULT

  return { type: 'edge-strip', value: clamp01(raw.value), width }
}

/**
 * 宿主侧校验：进渲染前统一走这一道。
 * 数值夹到 0..1、未知层丢弃——模块给什么都不能让柱体画不出来。
 */
export function clampSpec(raw: BarSpec): BarSpec {
  return {
    version: 2,
    module: typeof raw.module === 'string' ? raw.module : '',
    fill: {
      value: clamp01(raw.fill.value),
      // 未知色键回阶段色：宁可画成当前阶段，也不要画成一条读不出含义的柱
      color:
        raw.fill.color === 'idle' ||
        raw.fill.color === 'deadline' ||
        raw.fill.color === 'overdue'
          ? raw.fill.color
          : 'phase',
    },
    layers: raw.layers.map(normalizeLayer).filter((layer): layer is BarEdgeStrip => layer !== null),
    phase: raw.phase === 'short_break' || raw.phase === 'long_break' ? raw.phase : 'focus',
    paused: Boolean(raw.paused),
    revision: Number.isFinite(raw.revision) ? raw.revision : 0,
  }
}

/** 柱宽夹进 2–12 vpx；非法值回默认 3。 */
export function clampColumnWidth(raw: number): number {
  if (!Number.isFinite(raw)) return BAR_WIDTH_DEFAULT
  return Math.min(BAR_WIDTH_MAX, Math.max(BAR_WIDTH_MIN, Math.round(raw)))
}

/**
 * 最多保留前 MAX_COLUMNS 条——顺序就是模块在面板里的顺序。
 * 超出部分直接丢弃而不是排队：柱体不该因为模块变多而无上限地占屏（ADR-003 §2.4）。
 *
 * **宽度 ≤ 0 的柱在这里消失**：0 的语义是"这条边不用补偿"（兜底柱，ADR-003 §2.4.2），
 * 不是"一条 0 像素宽的柱"。留着它会变成点不到的 DOM 节点，也会把厚度算成 0。
 */
export function clampColumns(columns: BarColumn[]): BarColumn[] {
  const kept = columns
    .filter((column) => !(Number.isFinite(column.width) && column.width <= 0))
    .slice(0, MAX_COLUMNS)
    .map((column) => ({
      width: clampColumnWidth(column.width),
      spec: clampSpec(column.spec),
    }))

  // 一条都不剩时补一条占位柱：柱体是唯一入口，厚度 0 会让整个应用消失（ADR-003 §2.4.2）
  return kept.length > 0
    ? kept
    : [{ width: BAR_WIDTH_DEFAULT, spec: idleSpec() }]
}

export function toneOf(spec: BarSpec): BarTone {
  if (spec.paused) return 'paused'
  // 计时柱的两种色都由 `fill.color` 决定，没有阶段可言
  if (spec.fill.color === 'deadline' || spec.fill.color === 'overdue') return spec.fill.color
  return spec.fill.color === 'idle' ? 'idle' : spec.phase
}

/** 没有模块占柱时的占位柱：满格灰块（ADR-003 §2.2）。 */
export function idleSpec(module = ''): BarSpec {
  return {
    version: 2,
    module,
    fill: { value: 1, color: 'idle' },
    layers: [],
    phase: 'focus',
    paused: false,
    revision: 0,
  }
}
