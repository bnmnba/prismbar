/**
 * 任意精度表达式计算器（ADR-014）。
 *
 * 支持 + − × ÷、嵌套括号、正负数、小数、任意长度整数。中间运算全部用 BigInt 有理数，
 * **没有一步落成浮点数**：0.1 + 0.2 精确等于 3/10，不会得到 0.30000000000000004。
 *
 * 出口只有 `toDecimal` 一处把有理数写成十进制——界面只能显示十进制。能写成有限小数的
 * （分母只含质因数 2 与 5）完整保留精确值；除不尽的四舍五入到 `DECIMAL_SCALE` 位，
 * 并用 `exact: false` 如实标注：近似值不许冒充精确值。
 */

import { t } from '../i18n'

/** 除不尽时保留的小数位数。20 位足够分开人的心算，也不会把结果行撑破。 */
export const DECIMAL_SCALE = 20

interface Rational {
  numerator: bigint
  denominator: bigint
}

export interface CalcOutcome {
  /** 十进制文本，不含「≈」（那个记号由界面按 `exact` 加） */
  text: string
  /** `false` = 除不尽，`text` 是四舍五入后的近似值 */
  exact: boolean
}

/** 解析失败是**输入**的一种（敲错一个括号），不是异常：返回文案而不是抛出。 */
export type CalcResult = ({ ok: true } & CalcOutcome) | { ok: false; message: string }

/** 最大公约数（欧几里得）。`gcd(0, n)` 是 n，0 也能约成 0/1。 */
function gcd(a: bigint, b: bigint): bigint {
  let left = a < 0n ? -a : a
  let right = b < 0n ? -b : b

  while (right !== 0n) {
    const rest = left % right
    left = right
    right = rest
  }

  return left
}

/** 约分，并把符号收到分子上：之后只判一处正负。 */
function fraction(numerator: bigint, denominator: bigint): Rational {
  if (denominator === 0n) {
    throw new Error(t('calc.err.divZero'))
  }

  const sign = denominator < 0n ? -1n : 1n
  const divisor = gcd(numerator, denominator)

  return {
    numerator: (numerator * sign) / divisor,
    denominator: (denominator * sign) / divisor,
  }
}

/** `12.34` → 1234/100 → 617/50。前导零与「12.」都由 BigInt 自己消化。 */
function parseNumber(value: string): Rational {
  const [integer = '', decimal = ''] = value.split('.')
  const digits = integer === '' ? `0${decimal}` : integer + decimal

  return fraction(BigInt(digits), 10n ** BigInt(decimal.length))
}

function add(a: Rational, b: Rational): Rational {
  return fraction(
    a.numerator * b.denominator + b.numerator * a.denominator,
    a.denominator * b.denominator,
  )
}

function subtract(a: Rational, b: Rational): Rational {
  return fraction(
    a.numerator * b.denominator - b.numerator * a.denominator,
    a.denominator * b.denominator,
  )
}

/** 乘法先交叉约分：不然 100 位数乘 100 位数，中间量会比结果大两个数量级。 */
function multiply(a: Rational, b: Rational): Rational {
  const left = gcd(a.numerator, b.denominator)
  const right = gcd(b.numerator, a.denominator)

  return fraction(
    (a.numerator / left) * (b.numerator / right),
    (a.denominator / right) * (b.denominator / left),
  )
}

function divide(a: Rational, b: Rational): Rational {
  if (b.numerator === 0n) {
    throw new Error(t('calc.err.divZero'))
  }

  return fraction(a.numerator * b.denominator, a.denominator * b.numerator)
}

/**
 * 递归下降：expression → term → unary → primary。
 *
 * 负号是单目运算而不是数字的一部分，`-(-3)` 与 `2*-3` 才不用特判；
 * 优先级由函数层次表达，不靠优先级表。
 */
class Parser {
  private position = 0
  private readonly input: string

  constructor(input: string) {
    this.input = input
  }

  private skipSpaces(): void {
    while (this.position < this.input.length && /\s/.test(this.input[this.position] ?? '')) {
      this.position++
    }
  }

  private peek(): string {
    this.skipSpaces()
    return this.input[this.position] ?? ''
  }

  private consume(): string {
    this.skipSpaces()
    const char = this.input[this.position] ?? ''
    this.position++
    return char
  }

  /** expression: term (('+' | '-') term)* */
  private expression(): Rational {
    let result = this.term()

    for (;;) {
      const op = this.peek()
      if (op !== '+' && op !== '-') break

      this.consume()
      const right = this.term()
      result = op === '+' ? add(result, right) : subtract(result, right)
    }

    return result
  }

  /** term: unary (('*' | '/') unary)* */
  private term(): Rational {
    let result = this.unary()

    for (;;) {
      const op = this.peek()
      if (op !== '*' && op !== '/') break

      this.consume()
      const right = this.unary()
      result = op === '*' ? multiply(result, right) : divide(result, right)
    }

    return result
  }

  /** unary: ('+' | '-') unary | primary */
  private unary(): Rational {
    const op = this.peek()

    if (op === '+' || op === '-') {
      this.consume()
      const result = this.unary()
      return op === '-' ? fraction(-result.numerator, result.denominator) : result
    }

    return this.primary()
  }

  /** primary: number | '(' expression ')' */
  private primary(): Rational {
    if (this.peek() === '(') {
      this.consume()
      const result = this.expression()

      if (this.consume() !== ')') {
        throw new Error(t('calc.err.parens'))
      }

      return result
    }

    return this.readNumber()
  }

  /** 读数字：`123`、`123.456`、`.456`、`123.`。 */
  private readNumber(): Rational {
    this.skipSpaces()

    const start = this.position
    let hasDigit = false
    let hasDot = false

    while (this.position < this.input.length) {
      const char = this.input[this.position] ?? ''

      if (char >= '0' && char <= '9') {
        hasDigit = true
        this.position++
        continue
      }

      if (char === '.' && !hasDot) {
        hasDot = true
        this.position++
        continue
      }

      break
    }

    if (!hasDigit) {
      throw new Error(t('calc.err.notDigit', { n: start + 1 }))
    }

    return parseNumber(this.input.slice(start, this.position))
  }

  parse(): Rational {
    if (this.input.trim() === '') {
      throw new Error(t('calc.err.empty'))
    }

    const result = this.expression()
    this.skipSpaces()

    if (this.position !== this.input.length) {
      const char = this.input[this.position] ?? ''
      throw new Error(t('calc.err.unknownChar', { n: this.position + 1, char }))
    }

    return result
  }
}

/**
 * 有理数 → 十进制字符串。
 *
 * 先看分母：只含 2 与 5 就能写成有限小数（`exact`），按 `max(个数)` 定小数位数，
 * 完整输出后去掉补位的 0；否则按 `DECIMAL_SCALE` 位 ROUND_HALF_UP，位数一位不少地留着
 * ——那串数字本身就是"这是近似值"的标记。
 */
function toDecimal(value: Rational): CalcOutcome {
  const negative = value.numerator < 0n
  const absNumerator = negative ? -value.numerator : value.numerator

  let rest = value.denominator
  let twos = 0
  let fives = 0

  while (rest % 2n === 0n) {
    rest /= 2n
    twos++
  }

  while (rest % 5n === 0n) {
    rest /= 5n
    fives++
  }

  const exact = rest === 1n
  const scale = exact ? Math.max(twos, fives) : DECIMAL_SCALE
  const factor = 10n ** BigInt(scale)
  const scaled = absNumerator * factor

  let quotient = scaled / value.denominator
  const remainder = scaled % value.denominator

  if (remainder * 2n >= value.denominator) {
    quotient++
  }

  const sign = negative && quotient !== 0n ? '-' : ''

  if (scale === 0) {
    return { text: `${sign}${quotient}`, exact }
  }

  const integerPart = quotient / factor
  const digits = (quotient % factor).toString().padStart(scale, '0')
  const decimalPart = exact ? digits.replace(/0+$/, '') : digits

  return {
    text: `${sign}${integerPart}${decimalPart === '' ? '' : `.${decimalPart}`}`,
    exact,
  }
}

/**
 * 界面显示 × ÷ −，键盘上敲的是 * / -。同一件事允许两种写法，
 * 但算式内部只留一种字符——别名只在入口翻译这一次。
 */
function canonical(expression: string): string {
  return expression
    .replace(/×/g, '*')
    .replace(/÷/g, '/')
    .replace(/−/g, '-')
    .replace(/（/g, '(')
    .replace(/）/g, ')')
}

/** 算一串算式。除不尽时 `exact` 为假，`text` 是近似值。 */
export function calculate(expression: string): CalcResult {
  try {
    const value = new Parser(canonical(expression)).parse()
    return { ok: true, ...toDecimal(value) }
  } catch (error) {
    // 这里 catch 的是"用户敲错了"：文案原样交给界面显示，不是异常，不写 error 日志。
    return { ok: false, message: error instanceof Error ? error.message : t('calc.err.unparsable') }
  }
}
