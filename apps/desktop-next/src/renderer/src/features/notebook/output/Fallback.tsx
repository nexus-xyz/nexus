import { useMemo } from 'react'
import { Text } from './Text'
import { readHtml } from './words'

export function Fallback({ html, plain, scripts }: { html: string; plain?: string; scripts: boolean }) {
  const { text, notice } = useMemo(() => plain?.trim() ? { text: plain, notice: undefined } : readHtml(html), [html, plain])
  if (text) return <Text text={text} />
  if (scripts || text === '') return null
  return <p className="text-sm break-words text-muted-foreground">{notice}</p>
}
