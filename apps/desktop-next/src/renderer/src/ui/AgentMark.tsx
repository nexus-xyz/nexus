import { Bot } from 'lucide-react'
import { cn } from '@/lib/cn'
import { Icon } from './Icon'
import { LogoMarkSmall } from './Logo'

// The marks of agents and of the companies that make models. The drawings are the ones that the GPUI app ships, unchanged
// (apps/desktop/assets/marks in this repository). Each is a trademark of its owner: NOTICE says where they come from and
// what they are used for. An agent or a maker without one gets the same plain glyph.

/** Each drawing is a file of its own, painted through a mask in one colour: in the first load they would weigh 6 KB. */
const FILES = import.meta.glob<string>('./assets/marks/*.svg', { query: '?url&no-inline', import: 'default', eager: true })
const fileOf = (mark: string) => FILES[`./assets/marks/${mark}.svg`]

/** The colour of each mark. `currentColor`: the text's. */
const COLORS: Record<string, string> = {
  anthropic: '#d97757',
  openai: 'currentColor',
  google: '#8e75b2',
  grok: 'light-dark(#0a0a0a, #ffffff)',
  xai: 'light-dark(#000000, #ffffff)',
  deepseek: '#5786fe',
  meta: '#0467df',
  mistral: '#fa520f',
  qwen: '#6950ef',
  nvidia: '#76b900',
  zai: 'currentColor',
  github: 'currentColor',
}

// They are asked for at once, before anything is drawn, so that a list of agents opens with its marks in it. Kept here: a
// picture that nothing holds may be read again. `crossOrigin` as a mask asks, or it would not be the same request.
if (typeof Image !== 'undefined')
  Object.assign(window, {
    agentMarks: Object.values(FILES).map((src) => {
      const image = new Image()
      image.crossOrigin = 'anonymous'
      image.src = src
      return image
    }),
  })

/** Other names for the same mark: agents by what they run on, and makers as a model's id spells them. */
const SAME: Record<string, string> = { claude: 'anthropic', codex: 'openai', antigravity: 'google', muse: 'meta', vibe: 'mistral', gemini: 'google', alibaba: 'qwen', 'z-ai': 'zai', zhipu: 'zai', 'x-ai': 'xai' }

/** The mark of an agent (`claude`) or of a model's maker (`openai`). Beside its name, so it says nothing by itself. */
export function AgentMark({ of, size = 16, className }: { of: string | null | undefined; size?: number; className?: string }) {
  if (of === 'nexus') return <LogoMarkSmall className={cn('shrink-0 [[data-hide-agent-logos]_&]:hidden', className)} style={{ width: size, height: size }} />
  const mark = SAME[of ?? ''] ?? of ?? ''
  if (mark === 'opencode')
    return (
      // Two tones, and hardly any drawing.
      <svg viewBox="0 0 240 300" width={size} height={size} aria-hidden className={cn('shrink-0 [[data-hide-agent-logos]_&]:hidden', className)}>
        <path d="M180 240H60V120H180V240Z" style={{ fill: 'light-dark(#d2d2d2, #4b4b4b)' }} />
        <path d="M180 60H60V240H180V60ZM240 300H0V0H240V300Z" style={{ fill: 'light-dark(#1f1f1f, #eeeeee)' }} />
      </svg>
    )
  const file = fileOf(mark)
  if (!file) return <Icon icon={Bot} size={size} className={cn('text-icon', className)} />
  return <span aria-hidden className={cn('inline-block shrink-0 text-foreground [[data-hide-agent-logos]_&]:hidden', className)} style={{ width: size, height: size, backgroundColor: COLORS[mark], mask: `url("${file}") center / contain no-repeat` }} />
}
