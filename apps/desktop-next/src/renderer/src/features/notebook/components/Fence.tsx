import { type ComponentProps, createContext, type ReactNode, useContext } from 'react'
import { CodeBlockContainer, CodeBlockCopyButton, defaultComponents } from 'streamdown/core'
import { PART } from '../inner'
import { Code } from './Code'

/** Draws the picture or HTML that a `PART` fence stands for. */
export const Inner = createContext<(index: number) => ReactNode>(() => null)

/** Keep Streamdown's inline code, diagrams and math. Wrap ordinary examples like code cells. */
export function Fence(props: ComponentProps<typeof defaultComponents.code>) {
  const { children, className } = props
  const inner = useContext(Inner)
  const language = className?.match(/^language-(\S+)/)?.[1] ?? ''
  if (language === PART) return inner(Number(children))
  if (!('data-block' in props) || typeof children !== 'string' || ['mermaid', 'mmd', 'formula'].includes(language)) {
    return <defaultComponents.code {...props} />
  }
  return (
    // The list draws only the rows near the screen. Streamdown would also leave out a block that is off it, at a height
    // of 200 px, and the list would measure that.
    <CodeBlockContainer dir="ltr" language={language} style={{ contentVisibility: 'visible' }}>
      <div>
        <div data-streamdown="code-block-actions" className="flex items-center">
          <CodeBlockCopyButton code={children} />
        </div>
      </div>
      <div data-streamdown="code-block-body" data-language={language}>
        {/* Room for Copy, so that it never covers code. */}
        <div className="pr-6">
          <Code source={children.replace(/\n$/, '')} language={language} />
        </div>
      </div>
    </CodeBlockContainer>
  )
}
