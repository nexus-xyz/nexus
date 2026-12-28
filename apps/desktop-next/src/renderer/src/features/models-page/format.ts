export const tokens = (n: number) => (n ? new Intl.NumberFormat(undefined, { notation: 'compact' }).format(n) : '–')
/** Of a million tokens. */
export const price = (text: string) => (text ? `$${text}` : '–')
/** A maker as it writes its own name. */
export const maker = (provider: string) => ({ anthropic: 'Anthropic', openai: 'OpenAI', xai: 'xAI', zai: 'Z.ai', minimax: 'MiniMax', deepseek: 'DeepSeek' })[provider] ?? provider.charAt(0).toUpperCase() + provider.slice(1)
