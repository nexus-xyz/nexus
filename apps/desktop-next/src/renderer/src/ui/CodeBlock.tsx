import { type CSSProperties, createContext, memo, useContext, useEffect, useState } from 'react'
import { Play } from 'lucide-react'
import { CodeBlockContainer, CodeBlockCopyButton, CodeBlockHeader, type CustomRendererProps, type HighlightResult } from 'streamdown/core'
import { IconButton } from './Button'
import { coloured, highlighter } from './highlighter'

/** Runs a command of an answer. Provided where there is a session that has a terminal. */
export const CommandRunner = createContext<((command: string) => void) | null>(null)

const SHELLS = new Set(['sh', 'bash', 'shell', 'zsh'])

/**
 * Code of an answer. Streamdown's own block draws the plain text first and its colours after, also when they are known.
 * This one draws with the colours at once if there are any: a session that is opened again does not change under the eye.
 */
export function CodeBlock({ code, language, isIncomplete }: CustomRendererProps) {
  const run = useContext(CommandRunner)
  const text = code.replace(/\n+$/, '')
  const colours = useColours(text, language, isIncomplete)
  return (
    <CodeBlockContainer dir="ltr" language={language} isIncomplete={isIncomplete}>
      <CodeBlockHeader language={language} />
      <div className="pointer-events-none absolute top-2 right-2 z-10 flex items-center">
        <div data-streamdown="code-block-actions" className="pointer-events-auto flex shrink-0 items-center">
          {run && !isIncomplete && SHELLS.has(language) && <IconButton icon={Play} label="Run" size="sm" onClick={() => run(code.trim())} />}
          <CodeBlockCopyButton code={code} />
        </div>
      </div>
      <div data-streamdown="code-block-body" data-language={language} className="overflow-x-auto">
        <pre>
          <code>{colours ? <Coloured lines={colours} /> : <Plain text={text} />}</code>
        </pre>
      </div>
    </CodeBlockContainer>
  )
}

/** Lines of a file, in its colours when its language is known. */
export function CodeLines({ text, language }: { text: string; language: string }) {
  const colours = useColours(text, language, false)
  return <code className="code-lines">{colours ? <Coloured lines={colours} /> : <Plain text={text} />}</code>
}

type Lines = HighlightResult['tokens']

/** The last colours stay while the worker reads what came since. None before the first. */
function useColours(code: string, language: string, isIncomplete: boolean): Lines | undefined {
  const [last, setLast] = useState<Lines>()
  const known = coloured(code, language)?.tokens
  useEffect(() => {
    if (known) return
    let on = true
    const take = ({ tokens }: HighlightResult) => on && setLast(tokens)
    const now = highlighter.highlight({ code, language: language as never, isIncomplete, themes: ['github-light', 'github-dark'] }, take)
    // Another block with the same words got them since this one was drawn: nobody calls then.
    if (now) take(now)
    return () => void (on = false)
  }, [code, language, isIncomplete, known])
  return known ?? last
}

const Plain = memo(({ text }: { text: string }) =>
  text.split('\n').map((line, at) => (
    <span key={at} className="block">
      {line || '\n'}
    </span>
  )),
)

const Coloured = memo(({ lines }: { lines: Lines }) =>
  lines.map((line, at) => (
    <span key={at} className="block">
      {line.some(({ content }) => content)
        ? line.map(({ content, color, htmlStyle }, n) => {
            const { color: light = color, ...rest } = htmlStyle ?? {}
            return (
              <span key={n} style={{ '--sdm-c': light, ...rest } as CSSProperties}>
                {content}
              </span>
            )
          })
        : '\n'}
    </span>
  )),
)
