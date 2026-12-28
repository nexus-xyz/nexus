export const tokens = (n: number) => (n ? new Intl.NumberFormat(undefined, { notation: 'compact' }).format(n) : '–')
/** Of a million tokens. */
export const price = (text: string) => (text ? `$${text}` : '–')
