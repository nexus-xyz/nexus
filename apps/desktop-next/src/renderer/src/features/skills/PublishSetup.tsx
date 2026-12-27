import { useQueries, useQueryClient } from '@tanstack/react-query'
import { useState } from 'react'
import { brief } from '@/lib/brief'
import { visible } from '@/lib/visible'
import { Row, useSave } from '@/features/settings'
import { runsOf } from '@/models/mcpServers'
import { call } from '@/services/platform'
import { Button, Checkbox, Collapse, Dialog } from '@/ui'
import { useAim } from '@/ui/aim'
import type { SetupFound } from '@shared/contract/setup'
import { shareable } from '@shared/mcp'
import { type MySkill, setupSummary } from '@shared/rest/catalog'

/** Everything that others will see of a setup, before it is published. What is not on it does not go out. */
export function PublishSetup({ skills, servers, close, published }: { skills: MySkill[]; servers: SetupFound[]; close(): void; published(link: { handle: string; slug: string }): void }) {
  const client = useQueryClient()
  const { save, busy, error } = useSave()
  const [out, setOut] = useState<Record<string, boolean>>({})
  const [read, setRead] = useState<string>()
  const files = useQueries({ queries: skills.map(({ id, version }) => ({ queryKey: ['skills', 'file', id, version], queryFn: () => call('catalog.skillFile', { id, version }) })) })
  const checked = servers.map((row) => ({ row, ...(row.cut ? { why: 'something that looked like a key was left out of it' } : shareable(row.server!)) }))
  const chosen = {
    skills: skills.filter((one) => !out[one.id]),
    servers: checked.flatMap((one) => ('server' in one && !out[one.row.key] ? [one.server] : [])),
  }
  const total = chosen.skills.length + chosen.servers.length
  // Nobody agrees to a text that is not there yet.
  const loaded = skills.every((one, at) => out[one.id] || files[at]!.data)
  const failed = files.find((one) => one.error)?.error
  const aim = useAim(`${total}`, loaded)
  const publish = () =>
    void save(async () => {
      published(await call('catalog.publishSetup', { skills: chosen.skills.map(({ id, version }) => ({ id, version })), servers: chosen.servers }))
      void client.invalidateQueries({ queryKey: ['skills', 'published'] })
    }).then((done) => done && close())
  const pick = (key: string, name: string) => <Checkbox label={`Publish ${name}`} checked={!out[key]} disabled={busy} onCheckedChange={(next) => setOut((all) => ({ ...all, [key]: next !== true }))} />
  return (
    <Dialog
      open
      onOpenChange={(open) => !open && !busy && close()}
      title="Publish as a setup?"
      description="Anyone with the link can view and add it. It also shows on your public profile. This is all that others will see."
      cancel="Cancel"
      className="w-[min(600px,calc(100vw-32px))]"
      footer={
        <Button variant="primary" loading={busy} disabled={!total || !loaded} {...aim(publish)}>
          Publish
        </Button>
      }
    >
      <div className="scroll-y -mx-5 max-h-[55vh] divide-y divide-border px-5">
        <Row label="My setup" hint={total ? setupSummary(chosen.skills.length, chosen.servers.length) : 'Nothing is selected.'} />
        {skills.map((skill, at) => {
          const text = files[at]!.data?.content
          return (
            <div key={skill.id}>
              <Row lead={pick(skill.id, skill.name)} label={skill.name} hint={brief(skill.description)}>
                <Button size="sm" disabled={text === undefined} aria-expanded={read === skill.id} aria-label={`Show the text of ${skill.name}`} onClick={() => setRead(read === skill.id ? undefined : skill.id)}>
                  {read === skill.id ? 'Hide text' : 'Show text'}
                </Button>
              </Row>
              <Collapse open={read === skill.id}>
                <pre className="selectable mb-3 max-h-60 overflow-auto rounded-sm bg-hover p-3 font-hint whitespace-pre-wrap">{text && visible(text)}</pre>
              </Collapse>
            </div>
          )
        })}
        {checked.map((one) =>
          'server' in one ? (
            <Row
              key={one.row.key}
              lead={pick(one.row.key, one.server.name)}
              label={one.server.name}
              hint={
                <>
                  <code className="selectable block font-hint break-all whitespace-pre-wrap text-foreground">{runsOf(one.server.runs)}</code>
                  {!!one.server.secrets?.length && (
                    <span className="block">
                      Asks for {one.server.secrets.map((secret) => secret.name).join(', ')}. Only {one.server.secrets.length === 1 ? 'the name is' : 'the names are'} published.
                    </span>
                  )}
                </>
              }
            />
          ) : (
            <Row key={one.row.key} label={one.row.server!.name} hint={`Left out: ${one.why}.`} />
          ),
        )}
      </div>
      {(error || failed) && (
        <p role="alert" className="pt-3 text-sm text-destructive">
          {error ? `Not published. ${error}` : `Couldn't load what would be published. ${failed!.message}`}
        </p>
      )}
    </Dialog>
  )
}
