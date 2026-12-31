import { throughNexus } from '@/lib/payers'
import { useEffect, useRef, useState } from 'react'
import { Zap } from 'lucide-react'
import { Chip } from '@/features/composer'
import { lookAtAgents } from '@/models/agents'
import { loadPart, part } from '@/models/registry'
import { agentName, modelName, planOf } from '@/lib/format'
import { AgentMark, Icon, markOfModel, Popover, PopoverContent, PopoverTrigger, Tooltip } from '@/ui'
import { setOpen as setActiveOpen, usePicker } from './active'
import { effortWord } from './efforts'
import { after, walked } from './modes'
import type { PanelProps } from './Panel'
import { Permissions } from './Permissions'
import type { PickerProps } from './types'

const Panel = part<PanelProps>(() => import('./Panel').then((m) => m.Panel))

/** Two choices in the tray: which model answers, on which account and how hard it thinks; and what it may do without asking. */
export function ModelPicker(props: PickerProps) {
  const { agent, model, effort, mode, fast, choices, main = true } = props
  const [own, setOwn] = useState(false)
  const shared = usePicker((s) => s.open)
  const [open, setOpen] = main ? [shared, setActiveOpen] : [own, setOwn]

  // The accounts are read before the picker opens, so that it opens whole.
  const here = props.at?.server === 'local'
  useEffect(() => void ((here || open) && lookAtAgents()), [here, open])

  const now = useRef(props)
  useEffect(() => void (now.current = props))
  useEffect(() => {
    if (!main) return
    const active = {
      nextModel() {
        const next = after((now.current.choices?.model ?? []).map(({ value }) => value), now.current.model ?? '')
        if (next && next !== now.current.model) now.current.onPick({ model: next })
      },
      nextEffort() {
        const next = after(['', ...(now.current.choices?.effort ?? []).map(({ value }) => value)], now.current.effort ?? '')
        if (next !== undefined && next !== (now.current.effort ?? '')) now.current.onPick({ effort: next })
      },
      nextMode() {
        const next = after(walked(now.current.choices?.mode ?? []), now.current.mode ?? '')
        if (next && next !== now.current.mode) now.current.onPick({ mode: next })
      },
    }
    usePicker.setState({ active, open: false, modes: false })
    return () => {
      if (usePicker.getState().active === active) usePicker.setState({ active: undefined, open: false, modes: false })
    }
  }, [main])

  // The row knows the model before its list is there.
  const known = choices?.model.find(({ value }) => value === model)?.name ?? (model ? modelName(model) : agentName(agent))
  const level = effortWord(choices?.effort, effort)
  const { provider } = props
  const pays = provider?.startsWith('subscription') ? (props.creditsUntil ? `On ${planOf(agent)} usage credits` : `On your ${planOf(agent)} plan`) : props.ownKey ? `On ${props.ownKey.name}` : provider === 'nexus' ? (props.creditsUntil ? 'On Nexus credits' : `On ${throughNexus(agent)}`) : 'Model and effort'
  return (
    <>
      <Popover open={open} onOpenChange={setOpen}>
        <Tooltip label={pays}>
          <PopoverTrigger asChild>
            <Chip onPointerEnter={() => void loadPart(Panel)} className="text-foreground!" aria-label={`Model: ${[known, level].filter(Boolean).join(' ')}${fast ? ', fast mode' : ''}`} mark={<AgentMark of={markOfModel(model, agent)} size={15} />} after={fast && <Icon icon={Zap} size={13} className="text-icon" />}>
              {known}
              {level && ' '}
              {level && <span className="ml-0.5 text-muted-foreground">{level}</span>}
            </Chip>
          </PopoverTrigger>
        </Tooltip>
        <PopoverContent align="end" need={300} className="flex max-h-(--radix-popover-content-available-height) w-[420px] max-w-(--radix-popover-content-available-width) flex-col overflow-hidden p-0">
          <Panel {...props} onClose={() => setOpen(false)} />
        </PopoverContent>
      </Popover>
      {!!choices?.mode.length && <Permissions agent={agent} mode={mode} choices={choices.mode} main={main} onPick={(mode) => props.onPick({ mode })} />}
    </>
  )
}
