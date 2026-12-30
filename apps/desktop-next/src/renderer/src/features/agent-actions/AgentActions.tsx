import { useQuery } from '@tanstack/react-query'
import { Block, Loaded, Note, Row, Section, useSave } from '@/features/settings'
import { call } from '@/services/platform'
import { Checkbox, Segmented, Switch } from '@/ui'
import { STATE_ACTIONS, type ActionScope, type Asker, type Grant, type Grants } from '@shared/rest/agentActions'
import { ACTION_LABELS, limitsOf } from '@shared/rest/agentActionsWords'

const KEY = ['agent-actions']
const ORG = 'Your organization does not allow this.'

/** What bots and cloud sessions may change in the app for the person. Gateway checks each request against it. */
export function AgentActions() {
  const grants = useQuery({ queryKey: KEY, queryFn: () => call('agentActions.grants') })
  return (
    <Loaded query={grants} what="what agents may do">
      {(all) =>
        all ? (
          <>
            <Group grants={all} asker="bots" title="Bots" anchor="bots" hint="Your bots, as they run." />
            <Group grants={all} asker="cloudSessions" title="Cloud sessions" anchor="cloud-sessions" hint="Your sessions that run in the cloud." />
          </>
        ) : (
          <Note>This Nexus server doesn&apos;t let agents change the app.</Note>
        )
      }
    </Loaded>
  )
}

function Group({ grants, asker, title, anchor, hint }: { grants: Grants; asker: Asker; title: string; anchor: string; hint: string }) {
  const { save, status } = useSave(KEY)
  const own = grants[asker]
  const limits = limitsOf(grants, asker)
  const change = (next: Partial<Grant>) => void save(() => call('agentActions.setGrants', { change: { [asker]: next } }))
  const toggle = (action: (typeof STATE_ACTIONS)[number], on: boolean) => change({ state: on ? STATE_ACTIONS.filter((one) => one === action || own.state.includes(one)) : own.state.filter((one) => one !== action) })
  return (
    <Section title={title} hint={hint} anchor={anchor} action={status}>
      <Block label="Change sessions and projects" hint={limits.state.size ? 'Grayed out: your organization does not allow it.' : undefined}>
        <div className="grid grid-cols-[repeat(auto-fill,minmax(10rem,1fr))] gap-x-4 gap-y-2.5">
          {STATE_ACTIONS.map((action) => {
            const blocked = limits.state.has(action)
            return (
              <label key={action} className="flex items-center gap-2 text-sm text-foreground has-disabled:text-muted-foreground" title={blocked ? ORG : undefined}>
                <Checkbox label={ACTION_LABELS[action]} checked={!blocked && own.state.includes(action)} disabled={blocked} onCheckedChange={(on) => toggle(action, on)} />
                {ACTION_LABELS[action]}
              </label>
            )
          })}
        </div>
      </Block>
      <Row label="Use the app window" hint="Open a session, open Settings, fold projects." lock={limits.window ? ORG : undefined}>
        <Switch label="Use the app window" checked={!limits.window && own.window} onCheckedChange={(window) => change({ window })} />
      </Row>
      <Row label="Whose sessions" hint={limits.team ? 'Your organization allows your own sessions only.' : undefined}>
        <Segmented<ActionScope>
          label="Whose sessions"
          value={limits.team ? 'own' : own.scope}
          onValueChange={(scope) => change({ scope })}
          options={[
            { value: 'own', label: 'Your own' },
            { value: 'team', label: 'Your team’s', disabled: limits.team },
          ]}
        />
      </Row>
    </Section>
  )
}
