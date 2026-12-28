import './ui/styles.css'
import type { PillState, WebSay } from '@shared/contract'

// The small window over other apps while an agent uses the Browser (src/main/web/pill.ts). It has no React and no
// connection: it draws what main sends, and says four words back.

const bridge = window.nexus!
const root = document.getElementById('pill')!
root.className = 'drag flex h-10 items-center gap-1 rounded-full bg-menu m-1 pl-3 pr-1.5 text-sm text-foreground shadow-pop ring-1 ring-ring-menu select-none'

let now: PillState | undefined
const say = (say: WebSay) => now && void bridge.call('app.web.say', { session: now.session, say })

function button(label: string, word: WebSay) {
  const made = document.createElement('button')
  made.type = 'button'
  made.textContent = label
  made.className = 'no-drag transition-state h-7 shrink-0 rounded-full px-2.5 font-medium hover:bg-hover active:bg-pressed'
  made.onclick = () => say(word)
  return made
}

const dot = document.createElement('span')
const words = button('', 'show')
words.className = 'no-drag min-w-0 flex-1 truncate text-left'
root.append(dot, words, button('Pause', 'pause'), button('Take over', 'take-over'), button('Stop', 'stop'))

bridge.on('app.web.pill', (state) => {
  now = state
  const { agent, site, title } = state
  const at = site && ` on ${site}`
  const waits = agent.ask || agent.handOver
  words.textContent = agent.ask ? `Nexus has a question for you${at}` : agent.handOver ? `Type ${agent.handOver} yourself` : agent.paused ? 'Paused' : `${agent.doing ?? 'Using the browser'}${at}`
  words.title = `${title}: show it`
  dot.className = `mr-1 size-2 shrink-0 rounded-full ${waits ? 'bg-waiting' : 'bg-info'}`
  const held = agent.paused || agent.handOver
  root.children[2]!.replaceWith(held ? button('Resume', 'resume') : button('Pause', 'pause'))
})
