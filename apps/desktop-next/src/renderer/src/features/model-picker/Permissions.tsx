import { useState } from 'react'
import type { Choice } from '@shared/nexus-kit/protocol/types'
import { Chip } from '@/features/composer'
import { Icon, Menu, MenuCheckItem, MenuContent, MenuLabel, MenuSeparator, MenuTrigger } from '@/ui'
import { setModes, usePicker } from './active'
import { modeName, NEVER_ASKS } from '@/lib/agentWords'
import { kept } from '@/models/kept'
import { openOverlay } from '@/models/overlay'
import { modeDoes, modeIcon, nameOf } from './modes'

/** What a mode is, at a glance. The one that never asks is the only one in colour. */
const ModeMark = ({ mode, size = 16 }: { mode: string | null | undefined; size?: number }) => <Icon icon={modeIcon(mode)} size={size} className={mode === NEVER_ASKS ? 'text-destructive' : 'text-icon'} />

/** Whether the person said yes once to an agent that never asks. */
const useWarned = kept<boolean>('never-asks')
/** The first time, what it can do is said in full. After that the pick alone is enough. */
function pickNever(pick: () => void) {
  if (useWarned.getState().said) return pick()
  const run = () => (useWarned.put('said', true), pick(), Promise.resolve())
  openOverlay('confirm', { ask: { title: 'Let the agent do everything?', body: 'It can change any file, run any command and use the internet. It never asks, and nothing checks it. Safest in a sandbox or a virtual machine.', action: 'Do everything', danger: true, run } })
}

/** What the agent may do without asking. In a narrow box its icon stays, and with it the colour of the one that never asks. */
export function Permissions({ agent, mode, choices, main, onPick }: { agent: string | null | undefined; mode: string | null | undefined; choices: readonly Choice[]; main: boolean; onPick(mode: string): void }) {
  const shared = usePicker((s) => s.modes)
  const [own, setOwn] = useState(false)
  const now = choices.find(({ value }) => value === mode)
  const name = now ? nameOf(now) : mode ? modeName(mode) : 'Permissions'
  return (
    <Menu open={main ? shared : own} onOpenChange={main ? setModes : setOwn}>
      <MenuTrigger asChild>
        <Chip spare aria-label={`Permissions: ${name}`} mark={<ModeMark mode={mode} size={15} />}>
          {name}
        </Chip>
      </MenuTrigger>
      <MenuContent align="end" className="w-96">
        <MenuLabel>Permissions</MenuLabel>
        {choices.map((one) => ({ value: one.value, name: nameOf(one) })).map(({ value, name }) => (
          <span key={value} className="contents">
            {value === NEVER_ASKS && <MenuSeparator />}
            <MenuCheckItem checked={value === mode} mark={<ModeMark mode={value} />} detail={modeDoes(agent, value)} onSelect={() => value !== mode && (value === NEVER_ASKS ? pickNever(() => onPick(value)) : onPick(value))}>
              {name}
            </MenuCheckItem>
          </span>
        ))}
      </MenuContent>
    </Menu>
  )
}
