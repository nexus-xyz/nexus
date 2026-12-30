import type { ComponentProps } from 'react'
import { CodeBlockContainer, CodeBlockCopyButton, defaultComponents } from 'streamdown/core'
import { Code } from './Code'

/** Keep Streamdown's inline code, diagrams and math. Wrap ordinary examples like code cells. */
export function Fence(props: ComponentProps<typeof defaultComponents.code>) {
  const { children, className } = props
  const language = className?.match(/^language-(\S+)/)?.[1] ?? ''
  if (!('data-block' in props) || typeof children !== 'string' || ['mermaid', 'mmd', 'formula'].includes(language)) {
    return <defaultComponents.code {...props} />
  }
  return (
    <CodeBlockContainer dir="ltr" language={language}>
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
