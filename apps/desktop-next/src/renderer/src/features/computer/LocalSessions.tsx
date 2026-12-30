import { useQuery } from '@tanstack/react-query'
import { Copy } from 'lucide-react'
import { useState } from 'react'
import { Loaded, PageSearch, Row, Section, Waiting } from '@/features/settings'
import { age } from '@/lib/format'
import { notify } from '@/models/notices'
import { call } from '@/services/platform'
import { Badge, Button } from '@/ui'
import { SwitchRow } from './EngineSettings'
import { useHistorySetting } from './history'

export function LocalSessions() {
  const { on, lock, canChange, query: setting } = useHistorySetting()
  // Not one title is read while it is off.
  const conversations = useQuery({ queryKey: ['other-conversations'], queryFn: () => call('local.history'), enabled: !!on })
  const [query, setQuery] = useState('')
  const [all, setAll] = useState(false)
  if (on === undefined) return setting.isError ? <Loaded query={setting} what="your conversations">{() => null}</Loaded> : <Waiting what="your conversations" />
  const label = 'Show Claude Code and Codex conversations'
  const foot = 'Nothing leaves this computer. Nexus only reads the titles and folders.'
  return (
    <>
      {(canChange || !on) && (
        <Section anchor="history" foot={foot}>
          {canChange ? <SwitchRow label={label} {...(lock && { lock })} on={on} change={(localHistory) => ({ localHistory })} /> : <Row label="Local conversation history is off" />}
        </Section>
      )}
      {on && <Loaded query={conversations} what="your conversations">
        {(history) => {
          const found = history.filter((one) => `${one.title} ${one.folder}`.toLowerCase().includes(query.toLowerCase()))
          const shown = all || query ? found : found.slice(0, 10)
          return (
            <>
              <PageSearch label="Search conversations" value={query} onChange={(e) => setQuery(e.target.value)} />
              <Section anchor={canChange ? undefined : 'history'} foot={canChange ? undefined : foot}>
                {shown.map((one) => (
                  <Row key={`${one.agent}${one.id}`} label={one.title || 'Untitled'} hint={`${one.folder || 'Unknown folder'} · ${age(one.at, Date.now())}`}>
                    <Badge>{one.agent === 'claude' ? 'Claude Code' : 'Codex'}</Badge>
                    <Button
                      size="sm"
                      icon={Copy}
                      onClick={() => void navigator.clipboard.writeText(one.agent === 'claude' ? `claude --resume ${one.id}` : `codex resume ${one.id.split('-').slice(-5).join('-')}`).then(() => notify('Copied the resume command'))}
                    >
                      Resume command
                    </Button>
                  </Row>
                ))}
                {found.length === 0 && <Row label={query ? 'Nothing matches' : 'No conversations on this computer yet'} />}
              </Section>
              {!query && found.length > 10 && (
                <Button size="sm" onClick={() => setAll(!all)}>
                  {all ? 'Show fewer' : `Show all ${found.length}`}
                </Button>
              )}
            </>
          )
        }}
      </Loaded>}
    </>
  )
}
