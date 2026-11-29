/**
 * 面板里的时间文案。三个模块都要用，所以只写一份。
 *
 * 这里的函数**只做格式化**，不参与任何状态判定——阶段、剩余、比例都由 Rust 或
 * 派生量那层算好（ADR-004 §7）。
 *
 * 日期与时长都**跟界面语言**，不跟系统区域设置拉（ADR-020 §5）：一个把界面切成英文
 * 的人，不该还看到"11月24日"。
 */

import { t } from '../i18n'

const pad = (value: number) => String(value).padStart(2, '0')

/** 月份缩写在词典里，不在代码里——它也是要翻译的东西（`Jan` / `1月`）。 */
function monthName(month: number): string {
  const names = t('format.months.short').split(',')
  return names[month - 1] ?? String(month)
}

/**
 * 秒 → `12 分 30 秒` / `1 时 05 分 03 秒`。
 *
 * 不足一小时不写"0 时"：番茄钟最长 120 分钟，绝大多数时候那个 0 只是噪音。
 */
export function formatDuration(totalSeconds: number): string {
  const safe = Math.max(0, Math.round(totalSeconds))
  const hours = Math.floor(safe / 3600)
  const minutes = Math.floor((safe % 3600) / 60)
  const seconds = safe % 60

  if (hours > 0) {
    return t('format.duration.hms', { h: hours, m: pad(minutes), s: pad(seconds) })
  }
  return t('format.duration.ms', { m: minutes, s: pad(seconds) })
}

/** UTC 秒 → `2026年11月22日 19:40:12` / `Nov 22, 2026 19:40:12`（本地时区）。 */
export function formatMoment(unixSeconds: number | null): string {
  if (unixSeconds === null) return '—'
  const at = new Date(unixSeconds * 1000)
  return t('format.moment.full', {
    y: at.getFullYear(),
    m: at.getMonth() + 1,
    d: at.getDate(),
    mon: monthName(at.getMonth() + 1),
    time: `${pad(at.getHours())}:${pad(at.getMinutes())}:${pad(at.getSeconds())}`,
  })
}

/**
 * UTC 秒 → `11月24日 08:41` / `Nov 24, 08:41`（本地时区）。行下的注解用这一版。
 *
 * 当年不写年份：注解只回答"哪天的几点"，年份是噪音；跨年才带年，否则"明年 3 月"
 * 会看起来像今年。秒只在目标不在整分上时补出来（周期单位是「秒」的时候会这样）。
 */
export function formatMomentShort(unixSeconds: number): string {
  const at = new Date(unixSeconds * 1000)
  const time = `${pad(at.getHours())}:${pad(at.getMinutes())}`
  const seconds = at.getSeconds() === 0 ? '' : `:${pad(at.getSeconds())}`
  const sameYear = at.getFullYear() === new Date().getFullYear()

  return t(sameYear ? 'format.moment.short' : 'format.moment.shortYear', {
    y: at.getFullYear(),
    m: at.getMonth() + 1,
    d: at.getDate(),
    mon: monthName(at.getMonth() + 1),
    time: `${time}${seconds}`,
  })
}

/**
 * 毫秒跨度 → `3 天 2 时` / `5 时 20 分` / `42 分`。
 *
 * 计时读数的刻度是**分**：先取整再拆分，不会出现"60 分""24 时"这类进位尾巴。
 * 倒计时可能很长（十年），所以最小单位到分就够，秒只在最后一分钟里才有意义——
 * 而那时用户看的是"还有 1 分"，不是"还有 47 秒"。
 */
export function formatSpan(ms: number): string {
  const total = Math.round(Math.abs(ms) / 60_000)
  if (total < 1) return t('format.span.underMinute')

  const days = Math.floor(total / 1440)
  const hours = Math.floor((total % 1440) / 60)
  const minutes = total % 60

  if (days > 0) return t('format.span.days', { d: days, h: hours })
  if (hours > 0) return t('format.span.hours', { h: hours, m: minutes })
  return t('format.span.minutes', { m: minutes })
}
