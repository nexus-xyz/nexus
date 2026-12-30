import type { CellFormat } from '@shared/nexus-kit/sheet'

// How a number looks: Excel's codes (`#,##0.00`), and the few looks that a sheet has.

type Look = Pick<CellFormat, 'number' | 'decimals' | 'currency'>
export const DATE = 'yyyy-mm-dd'
const digits = (count: number) => (count ? `.${'0'.repeat(count)}` : '')
const SIGNS: Record<string, string> = { $: 'USD', '€': 'EUR', '£': 'GBP', '¥': 'JPY', '₹': 'INR', R$: 'BRL' }

/** The code for a look. Undefined: the one that every number has. */
export function codeOf({ number, decimals, currency = 'USD' }: Look): string | undefined {
  if (number === 'number') return `#,##0${digits(decimals ?? 2)}`
  if (number === 'percent') return `0${digits(decimals ?? 0)}%`
  if (number === 'date') return DATE
  if (number === 'text') return '@'
  if (number === 'currency') return `${currency === 'USD' ? '"$"' : `[$${Object.keys(SIGNS).find((sign) => SIGNS[sign] === currency) ?? `${currency} `}]`}#,##0${digits(decimals ?? 2)}`
  return decimals === undefined ? undefined : `0${digits(decimals)}`
}

/** The codes that a workbook names by number only. */
export const BUILT_IN: Record<number, string> = {
  1: '0', 2: '0.00', 3: '#,##0', 4: '#,##0.00', 5: '"$"#,##0', 6: '"$"#,##0', 7: '"$"#,##0.00', 8: '"$"#,##0.00', 9: '0%', 10: '0.00%',
  14: DATE, 15: DATE, 16: DATE, 17: DATE, 18: 'h:mm', 19: 'h:mm', 20: 'h:mm', 21: 'h:mm', 22: DATE,
  27: DATE, 28: DATE, 29: DATE, 30: DATE, 31: DATE, 34: DATE, 35: DATE, 36: DATE, 45: 'h:mm', 46: 'h:mm', 47: 'h:mm', 50: DATE, 51: DATE, 52: DATE, 53: DATE, 54: DATE, 57: DATE, 58: DATE,
  37: '#,##0', 38: '#,##0', 39: '#,##0.00', 40: '#,##0.00', 41: '#,##0', 42: '"$"#,##0', 43: '#,##0.00', 44: '"$"#,##0.00', 49: '@',
}

/** The look a code gives. `time`: a time of the day, which a sheet has no look for. */
export function lookOf(code: string): Look & { time?: true } {
  // What comes after the first `;` is for numbers under zero.
  const first = code.slice(0, 255).split(/;(?=(?:[^"]*"[^"]*")*[^"]*$)/)[0]!
  const money = /\[\$([^\]-]*)(?:-[^\]]*)?\]/.exec(first)?.[1]?.trim() ?? /R\$|[$€£¥₹]/.exec(first.replace(/\[[^\]]*\]/g, ''))?.[0]
  const bare = first.replace(/"[^"]*"|\\.|[_*]./g, '').replace(/\[(?!h+\]|m+\]|s+\])[^\]]*\]/gi, '')
  if (/general/i.test(bare)) return {}
  if (bare.trim() === '@') return { number: 'text' }
  if (/[yd]|(?<!h.*)m(?!.*s)/i.test(bare)) return { number: 'date' }
  if (/[hs]/i.test(bare)) return { time: true }
  const decimals = Math.min(10, /\.([0#?]+)/.exec(bare)?.[1]?.length ?? 0)
  if (bare.includes('%')) return { number: 'percent', ...(decimals && { decimals }) }
  const currency = money && (SIGNS[money] ?? (/^[A-Z]{3}$/.test(money) ? money : undefined))
  if (currency) return { number: 'currency', ...(currency !== 'USD' && { currency }), ...(decimals !== 2 && { decimals }) }
  if (/e[+-]/i.test(bare) || bare.includes('/') || !/[0#]/.test(bare)) return {}
  if (/[#0],[#0]/.test(bare)) return { number: 'number', ...(decimals !== 2 && { decimals }) }
  return { decimals }
}
/** `0.75` of a day: `18:00`. */
export function timeOf(value: number): string {
  const seconds = Math.round((value - Math.floor(value)) * 86_400)
  const [h, m, s] = [Math.floor(seconds / 3600) % 24, Math.floor(seconds / 60) % 60, seconds % 60]
  return [h, m, ...(s ? [s] : [])].map((part) => String(part).padStart(2, '0')).join(':')
}
