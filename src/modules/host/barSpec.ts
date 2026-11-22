import type { BarEdgeStrip, BarLayer, BarSpec } from '../../types/bar'

const LAYER_WIDTH_DEFAULT = 3

function clamp01(value: number): number {
  if (!Number.isFinite(value)) return 0
  return Math.min(1, Math.max(0, value))
}

function normalizeLayer(raw: BarLayer): BarEdgeStrip | null {
  // 未知 type 一律忽略，让新版本模块在旧宿主上降级而不是崩掉（ADR-003 §2.3）
  if (raw.type !== 'edge-strip') return null

  const width = Number.isFinite(raw.width) ? Math.min(8, Math.max(1, raw.width ?? 0)) : LAYER_WIDTH_DEFAULT

  return {
    type: 'edge-strip',
    side: raw.side === 'out' ? 'out' : 'in',
    value: clamp01(raw.value),
    width,
  }
}

/**
 * 宿主侧校验：进渲染前统一走这一道。
 * 数值夹到 0..1、未知层丢弃、标签只认 `minutes`——模块给什么都不能让柱体画不出来。
 */
export function clampSpec(raw: BarSpec): BarSpec {
  const labelValue = raw.label?.kind === 'minutes' ? raw.label.value : null

  return {
    version: 1,
    owner: typeof raw.owner === 'string' ? raw.owner : '',
    fill: {
      value: clamp01(raw.fill.value),
      color: raw.fill.color === 'idle' ? 'idle' : 'phase',
    },
    layers: raw.layers.map(normalizeLayer).filter((layer): layer is BarEdgeStrip => layer !== null),
    label:
      labelValue !== null && Number.isFinite(labelValue)
        ? { kind: 'minutes', value: Math.max(0, labelValue) }
        : null,
    phase: raw.phase === 'short_break' || raw.phase === 'long_break' ? raw.phase : 'focus',
    paused: Boolean(raw.paused),
    revision: Number.isFinite(raw.revision) ? raw.revision : 0,
  }
}

/** 未占柱时的默认渲染：满格固定灰块、无标签（ADR-003 §2.4）。 */
export function idleSpec(): BarSpec {
  return {
    version: 1,
    owner: '',
    fill: { value: 1, color: 'idle' },
    layers: [],
    label: null,
    phase: 'focus',
    paused: false,
    revision: 0,
  }
}
