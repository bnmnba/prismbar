import type { BarColumn, BarEdgeStrip, BarLayer, BarSpec } from '../../types/bar'

/** 单条柱宽度区间（vpx，ADR-011 §2.5），与 Rust `models::layout` 同一口径。 */
export const BAR_WIDTH_MIN = 2
export const BAR_WIDTH_MAX = 12
/** 内容柱最多 4 条；兜底柱恒占最后一条，合计上限 5（ADR-003 §2.4）。 */
export const MAX_COLUMNS = 5

const STRIP_WIDTH_DEFAULT = 1
const STRIP_WIDTH_MAX = 2

/** 填充色键：暂停优先于阶段色，`idle` 表示这条柱没有阶段。 */
export type BarTone = 'focus' | 'short_break' | 'long_break' | 'paused' | 'idle'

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
      color: raw.fill.color === 'idle' ? 'idle' : 'phase',
    },
    layers: raw.layers.map(normalizeLayer).filter((layer): layer is BarEdgeStrip => layer !== null),
    phase: raw.phase === 'short_break' || raw.phase === 'long_break' ? raw.phase : 'focus',
    paused: Boolean(raw.paused),
    revision: Number.isFinite(raw.revision) ? raw.revision : 0,
  }
}

/** 柱宽夹进 2–12 vpx；非法值回默认 3。 */
export function clampColumnWidth(raw: number): number {
  if (!Number.isFinite(raw)) return 3
  return Math.min(BAR_WIDTH_MAX, Math.max(BAR_WIDTH_MIN, Math.round(raw)))
}

/**
 * 最多保留前 MAX_COLUMNS 条——顺序就是模块在面板里的顺序。
 * 超出部分直接丢弃而不是排队：柱体不该因为模块变多而无上限地占屏（ADR-003 §2.4）。
 */
export function clampColumns(columns: BarColumn[]): BarColumn[] {
  return columns.slice(0, MAX_COLUMNS).map((column) => ({
    width: clampColumnWidth(column.width),
    spec: clampSpec(column.spec),
  }))
}

export function toneOf(spec: BarSpec): BarTone {
  if (spec.paused) return 'paused'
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
