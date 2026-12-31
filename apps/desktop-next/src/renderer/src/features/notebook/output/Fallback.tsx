import { useMemo } from 'react'
import { Text } from './Text'
import { readHtml } from './words'

/** `prose`: the words of a text cell, which read in their own direction. */
export function Fallback({ html, plain, scripts, prose }: { html: string; plain?: string; scripts: boolean; prose?: boolean }) {
  const { text, notice } = useMemo(() => plain?.trim() ? { text: plain, notice: undefined } : readHtml(html), [html, plain])
  if (text) return prose ? <div dir="auto" className="space-y-3"><Text text={text} /></div> : <Text text={text} />
  if (scripts || text === '') return null
  return <p className="text-sm break-words text-muted-foreground">{notice}</p>
}
