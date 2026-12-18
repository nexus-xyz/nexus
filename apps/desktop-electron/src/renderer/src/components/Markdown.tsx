import { memo } from 'react'
import { Streamdown } from 'streamdown/core'
import { code } from '@streamdown/code'

// Agent answers. Streamdown handles half-written Markdown while a reply streams, and highlights code with Shiki.
// `streamdown/core` leaves raw HTML escaped, which is what an agent transcript wants.

const plugins = { code }

export const Markdown = memo(function Markdown({ text, streaming }: { text: string; streaming?: boolean }) {
  return (
    <div className="prose selectable">
      <Streamdown plugins={plugins} isAnimating={streaming} animated={streaming ? { animation: 'fadeIn', duration: 280, easing: 'ease-out' } : false} shikiTheme={['github-light', 'github-dark']}>
        {text}
      </Streamdown>
    </div>
  )
})
