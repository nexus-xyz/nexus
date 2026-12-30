import { useMemo } from 'react'
import { Text } from './Text'
import { words } from './words'

export function Fallback({ html, plain, scripts }: { html: string; plain?: string; scripts: boolean }) {
  const text = useMemo(() => plain?.trim() ? plain : words(html), [html, plain])
  if (text) return <Text text={text} />
  if (scripts || text === '') return null
  return <p className="text-sm text-faint">This output can't be shown.</p>
}
