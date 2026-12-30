import { useId, useState, type KeyboardEvent } from 'react'
import { useQuery } from '@tanstack/react-query'
import { Check, ChevronDown } from 'lucide-react'
import type { ThreadChoice } from '@shared/threadPlans'
import { core } from '@/services/core'
import { scopedStore } from '@/models/scope'
import { Button, Highlight, Icon } from '@/ui'
import { useThreadSession, useThreadAvailability } from '../board'
import { useAsked } from '../send'
import { asksNexus } from '../text'
import { command, choose, defaults, options, type Setting } from '../commands'

const useSettings = scopedStore<Record<string, ThreadChoice | undefined>>(() => ({}))

/** Each composer keeps its own unsent choice. A follow-up starts with the thread's last choice. */
export function useRequestControls(channel: string, root: string | undefined, at: string, text: string, write: (next: string) => void) {
  const list = useId()
  const { target, checking, retry, direct } = useThreadAvailability(channel)
  const link = useThreadSession(root, !!target)
  const busy = useAsked((all) => !!root && !!all[root]?.busy)
  const mine = !!target && (!root || (link.isSuccess && (!link.data || !!link.data.id)))
  const asking = asksNexus(text)
  const enabled = mine && !!target?.modelControls
  const draft = useSettings((all) => all[at])
  const choice = draft ?? link.data?.choice ?? defaults
  const [button, show] = useState<Setting>()
  const [index, select] = useState(0)
  const typed = command(text)
  const menu = enabled && (typed ?? (button && asking ? { field: button, search: '' } : undefined))
  const catalog = useQuery({
    queryKey: ['thread-choices', target?.agent, choice.model],
    staleTime: 30_000,
    enabled: enabled && (asking || !!typed),
    retry: false,
    queryFn: async () => (await core('cloud').call('resolveSessionStart', {
      project: null, where: { kind: 'cloud' }, text: '', agent: target!.agent,
      provider: `subscription:${target!.agent}:own`, ...(choice.model && { model: choice.model }),
    })).choices,
  })
  const entries = menu ? options(menu, catalog.data) : []
  const active = Math.min(index, entries.length - 1)
  const close = () => { show(undefined); select(0) }
  const open = (field: Setting) => {
    select(0)
    show(button === field ? undefined : field)
    write(text)
  }
  const pick = (n: number) => {
    const item = entries[n]
    if (!item || !menu) return
    close()
    if (menu.field === 'command') return write(`/${item.value} `)
    useSettings.setState({ [at]: choose(choice, menu.field, item.value) })
    write(typed ? '@nexus ' : text)
  }
  const key = (event: KeyboardEvent) => {
    if (!menu) return false
    if (event.key === 'Escape') {
      close()
      if (typed) write(asking ? '@nexus ' : '')
    } else if (event.key === 'Enter' || (event.key === 'Tab' && entries.length)) pick(active)
    else if (entries.length && (event.key === 'ArrowDown' || event.key === 'ArrowUp')) {
      const next = (active + (event.key === 'ArrowDown' ? 1 : -1) + entries.length) % entries.length
      select(next)
      event.currentTarget.closest('[data-composer]')?.querySelectorAll('[role=option]')[next]?.scrollIntoView({ block: 'nearest' })
    } else return false
    event.preventDefault()
    return true
  }
  const name = (field: Setting) => catalog.data?.[field].find((item) => item.value === choice[field])?.name || choice[field] || (field === 'model' ? 'Default model' : 'Default effort')
  const checkAgain = retry ?? (target && root && link.isError ? () => void link.refetch() : undefined)
  const warning = direct || (!asking && !typed) ? undefined
    : checkAgain ? "Couldn't check access to Nexus."
    : checking || (target && root && link.isPending) ? 'Checking access to Nexus…'
    : !target ? 'Nexus is unavailable in this channel.'
    : !mine ? 'Only the person who first asked Nexus can follow up.'
    : typed && !enabled ? 'Model selection is unavailable in this channel.'
    : undefined
  const controls = warning ? (
    <div role="status" className="mb-1 flex items-center gap-1 px-1 text-xs text-muted-foreground">
      {warning}
      {checkAgain && <Button size="sm" variant="ghost" onClick={checkAgain}>Try again</Button>}
    </div>
  ) : target && asking && (
    <div className="mb-1 flex flex-wrap items-center gap-1 text-xs text-muted-foreground">
      <span className="px-1">{`Your ${target.agent === 'codex' ? 'ChatGPT' : 'Claude'} plan · Visible to this thread`}</span>
      {enabled && (['model', 'effort'] as const).map((field) => (
        <Button key={field} variant="ghost" size="sm" className="max-w-full gap-1 px-1.5 text-xs" aria-label={field === 'model' ? 'Choose model' : 'Choose effort'} aria-expanded={!!menu && menu.field === field} onClick={() => open(field)}>
          <span className="truncate">{name(field)}</span><Icon icon={ChevronDown} size={12} />
        </Button>
      ))}
    </div>
  )
  const panel = menu && (
    <div id={list} role="listbox" aria-label="Nexus settings" className="scroll-y absolute bottom-full left-4 isolate z-10 mb-1 flex max-h-60 w-64 max-w-[90%] flex-col gap-px rounded-md bg-menu floats p-1 shadow-pop ring-1 ring-ring-menu">
      <Highlight of='[aria-selected="true"]' className="highlight-quick" />
      {entries.map((item, i) => (
        <button key={item.value} id={`${list}-${i}`} type="button" role="option" aria-selected={i === active} onMouseDown={(e) => e.preventDefault()} onClick={() => pick(i)} className="flex h-8 shrink-0 items-center gap-2 rounded-control px-2 text-left text-sm hover:bg-hover">
          <span className="min-w-0 flex-1 truncate">{item.label}</span>
          {menu.field !== 'command' && item.value === (choice[menu.field] ?? '') && <Icon icon={Check} size={14} />}
        </button>
      ))}
      {menu.field !== 'command' && (catalog.isPending || catalog.isError || !entries.length) && (
        <span role="status" className="p-2 text-xs text-muted-foreground">{catalog.isPending ? 'Loading options…' : catalog.isError ? "Couldn't load options." : 'No matching options'}</span>
      )}
    </div>
  )
  return {
    controls, panel, key, close, mine,
    list: menu ? list : undefined,
    option: menu && active >= 0 ? `${list}-${active}` : undefined,
    blocked: !!menu || !!warning || (asking && !!target && (!mine || busy || /^@nexus\s*$/i.test(text.trim()))),
    intent: !warning && target && asking && mine ? { agent: target.agent, choice: enabled ? draft : undefined } : undefined,
    reset: () => { close(); useSettings.setState({ [at]: undefined }) },
  }
}
