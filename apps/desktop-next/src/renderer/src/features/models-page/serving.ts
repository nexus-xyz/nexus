import type { Serving } from '@shared/rest/providers'

/** What the server does not say: who each one is. As the Providers tab of today's app and the website. */
export const ABOUT: Record<string, { about: string; site?: string }> = {
  anthropic: { about: 'An AI safety and research company that builds the Claude models. Founded 2021, based in San Francisco.', site: 'https://www.anthropic.com' },
  openai: { about: 'The lab behind GPT and ChatGPT. Founded 2015, based in San Francisco.', site: 'https://openai.com' },
  baseten: { about: "Runs open models. Nexus uses it for DeepSeek's models. Based in San Francisco.", site: 'https://www.baseten.co' },
  deepinfra: { about: "Runs open models. Nexus will use it for DeepSeek's models. Based in Palo Alto.", site: 'https://deepinfra.com' },
  google: { about: 'Runs its own Gemini models. Based in Mountain View.', site: 'https://ai.google.dev' },
  typesafe: { about: 'Its model Jev answers short questions with a fixed set of answers. Charged at list price.' },
}

export const STATE = { active: 'Active', later: 'Not available yet', decisions: 'Short decisions only' }

const plain = (n: number) => String(Number(n.toFixed(2)))
const UNKNOWN = ['–', 'Not published'] as const

/** Each figure: its name, the value and what it is part of. */
export function charges({ cacheRead, cacheWrite, searchUsd }: Serving): (readonly [string, string, string])[] {
  return [
    ['Cache read', ...(cacheRead === undefined ? UNKNOWN : cacheRead === null ? (['–', 'Each model has its own price'] as const) : ([`${plain(cacheRead * 100)}%`, "Of the model's input price"] as const))],
    [
      'Cache write',
      ...(!cacheWrite
        ? UNKNOWN
        : cacheWrite === 'model'
          ? (['–', 'Each model has its own price'] as const)
          : ([`${plain(cacheWrite.fiveMinutes)}× / ${plain(cacheWrite.oneHour)}×`, 'Of the input price, for 5 minutes / 1 hour'] as const)),
    ],
    ['Web search', ...(searchUsd === undefined ? UNKNOWN : searchUsd === null ? (['–', 'Not offered'] as const) : ([`$${plain(searchUsd * 1000)}`, 'For 1,000 searches'] as const))],
  ]
}

/** Those that only decide come last. */
export const inOrder = (all: Serving[]) => [...all].sort((a, b) => Number(a.state === 'decisions') - Number(b.state === 'decisions'))
