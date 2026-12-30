import { useEffect, useRef, useState } from 'react'
import { unnumbered } from './equations'
import { Text } from './Text'

export function formula(tex: string) {
  const value = tex.trim()
  for (const [left, right] of [['$$', '$$'], ['$', '$'], ['\\[', '\\]'], ['\\(', '\\)']] as const) {
    if (value.startsWith(left) && value.endsWith(right)) return unnumbered(value.slice(left.length, -right.length).trim())
  }
  return unnumbered(value)
}

// Use the same math engine as RichBlock, but keep the notebook's own alternative on a parse error.
export function Latex({ tex, plain }: { tex: string; plain?: string }) {
  const target = useRef<HTMLDivElement>(null)
  const [drawn, setDrawn] = useState<string>()
  useEffect(() => {
    let gone = false
    void Promise.all([import('katex'), import('katex/dist/katex.min.css')]).then(([katex]) => {
      if (gone || !target.current) return
      katex.default.render(formula(tex), target.current, { displayMode: true, trust: false, maxSize: 100 })
      setDrawn(tex)
    }).catch(() => {
      // Keep the text if the library fails to load or cannot draw this expression.
    })
    return () => void (gone = true)
  }, [tex])
  return (
    <>
      <div data-notebook-latex ref={target} hidden={drawn !== tex} className="selectable overflow-x-auto" />
      {drawn !== tex && <Text text={plain || tex} />}
    </>
  )
}
