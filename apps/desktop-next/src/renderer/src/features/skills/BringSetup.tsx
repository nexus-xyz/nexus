import { useQuery, useQueryClient } from '@tanstack/react-query'
import { useState } from 'react'
import { confirm, Loaded, Note, Row, Section, useSave, useWeb } from '@/features/settings'
import { useOffered } from '@/models/engineSettings'
import { changeMcpServer, type Offered, offersOf, runsOf, useMcpServers } from '@/models/mcpServers'
import { failed } from '@/models/notices'
import { call } from '@/services/platform'
import { Badge, Button, Checkbox } from '@/ui'
import type { SetupFound } from '@shared/contract/setup'
import type { McpServerInput } from '@shared/nexus-kit/protocol/types'
import type { MySkill } from '@shared/rest/catalog'
import { PublishSetup } from './PublishSetup'
import { OpenServers } from './Servers'
import { already, plan } from './setupPlan'

const KIND = { skill: 'skill', instructions: 'instructions', mcp: 'MCP server' }

export function BringSetup() {
  const client = useQueryClient()
  const [project, setProject] = useState<string | null>(null)
  const scan = useQuery({ queryKey: ['setup', project], queryFn: () => call('app.scanSetup', { project: project ?? undefined }), gcTime: 0 })
  const skills = useQuery({ queryKey: ['setup', 'skills'], queryFn: () => call('catalog.mine') })
  const instructions = useQuery({ queryKey: ['setup', 'instructions'], queryFn: () => call('instructions.get') })
  const [chosen, setChosen] = useState<Record<string, boolean>>({})
  const [done, setDone] = useState<string[] | null>(null)
  const [imported, setImported] = useState<MySkill[]>([])
  const save = useSave(['setup'])

  const offered = !!useOffered('mcpServers')
  const servers = useMcpServers()
  const [added, setAdded] = useState<SetupFound[]>([])

  const have = skills.data?.map((s) => s.name) ?? []
  const text = instructions.data?.text ?? ''
  const rows = scan.data ?? []
  const read = !!skills.data && !!instructions.data
  const there = servers.data?.servers ?? []
  /** Why a row adds nothing. */
  const why = (row: SetupFound) => {
    if (!row.server) return already(row, have, text)
    if (!offered) return "MCP servers can't be added on this version"
    if (!servers.data) return servers.error ? "Your MCP servers couldn't be loaded" : 'Loading your MCP servers'
    const same = offersOf([row.server], there)[0]!.same
    return same ? `Already in your MCP servers as ${same}` : ''
  }
  // A server is a program that will run: none is picked until the person picks it.
  const isPicked = (row: SetupFound) => !why(row) && (chosen[row.key] ?? row.picked)
  const picked = rows.filter(isPicked)
  const wanted = picked.filter((row) => row.server)
  const offers = new Map(offersOf(wanted.map((row) => row.server!), there).map((offer, at) => [wanted[at]!.key, offer]))

  const run = () =>
    void save.save(async () => {
      // What Nexus has is read again, so that nothing added since is written over.
      const [now, saved] = await Promise.all([call('catalog.mine'), call('instructions.get')])
      const made = plan(picked, now.map((s) => s.name), saved.text)
      const said: string[] = []
      for (const skill of made.skills) {
        try {
          await call('catalog.save', { content: skill.content })
          said.push(`${skill.name}: imported as a skill`)
        } catch (error) {
          said.push(`${skill.name}: not imported. ${(error as Error).message}`)
        }
      }
      if (made.instructions !== null) {
        await call('instructions.set', { text: made.instructions, version: saved.version })
        said.push('Instructions: added to your instructions. New agent sessions read them.')
      }
      const tools: SetupFound[] = []
      for (const [key, { server, same }] of offers) {
        if (same) said.push(`${server.name}: the same as ${same}, so it was added once`)
        else
          try {
            await changeMcpServer({ kind: 'add', server })
            tools.push(wanted.find((row) => row.key === key)!)
            said.push(`${server.name}: added to your MCP servers.${server.secrets?.length ? ` Add a value for ${server.secrets.map((one) => one.name).join(', ')} there.` : ''}`)
          } catch (error) {
            said.push(`${server.name}: not added. ${(error as Error).message}`)
          }
      }
      setAdded(tools)
      setDone([...said, ...made.skipped])
      // The import is done either way: without the new list there is just nothing to offer to publish.
      const after = await call('catalog.mine').catch(() => now)
      setImported(after.filter((skill) => !now.some((old) => old.id === skill.id)))
      setChosen({})
      await client.invalidateQueries({ queryKey: ['setup'] })
    })

  return (
    <>
      {done && (
        <Section title="Imported">
          {done.length ? done.map((line) => <Row key={line} label={line} />) : <Row label="Nothing new to save." />}
          {added.length > 0 && (
            <Row label="MCP servers" hint="Agents that start from now on can use them.">
              <OpenServers />
            </Row>
          )}
          {imported.length + added.length > 0 && <Publish skills={imported} servers={added} />}
        </Section>
      )}
      <Section
        title="Found on this computer"
        hint={project ? `And in ${project}` : undefined}
        foot="Nothing leaves this computer until you click Import, and the files here are never changed. The keys and tokens of your MCP servers are not copied: you add them in MCP servers."
        action={
          <div className="flex items-center gap-2">
            <Button size="sm" title="Also checks a project's .claude, .cursor, CLAUDE.md and AGENTS.md" onClick={() => void call('app.pickFolder').then((folder) => {
              if (folder) setProject(folder)
            }, failed("Couldn't open the folder picker"))}>
              Choose folder…
            </Button>
            <Button size="sm" onClick={() => void scan.refetch()} loading={scan.isFetching}>
              Scan again
            </Button>
          </div>
        }
      >
        <Loaded query={scan} what="this computer's setups">
          {(found) =>
            found.length === 0 ? (
              <Row label="Nothing found from Claude Code, Cursor or Codex" />
            ) : (
              <>
                {found.map((row) => {
                  const no = why(row)
                  return (
                    <Row
                      key={row.key}
                      lead={<Checkbox label={`Import ${row.name}`} checked={isPicked(row)} disabled={!!no} onCheckedChange={(next) => setChosen((c) => ({ ...c, [row.key]: next === true }))} />}
                      label={
                        <span className="flex items-center gap-2">
                          {row.name}
                          {row.project && <Badge tone="neutral">Project</Badge>}
                        </span>
                      }
                      hint={
                        <>
                          {[`${row.source} ${KIND[row.kind]} · ${row.origin}`, no, ...row.notes].filter(Boolean).join(' · ')}
                          {row.server && <Server server={row.server} was={offers.get(row.key)} />}
                        </>
                      }
                    />
                  )
                })}
              </>
            )
          }
        </Loaded>
      </Section>
      {(skills.error || instructions.error) && <Note tone="danger">Couldn&apos;t load what is already in Nexus: {(skills.error ?? instructions.error)!.message}</Note>}
      <div className="flex items-center justify-end gap-3">
        {save.status}
        <Button variant="primary" disabled={!read || !picked.length} loading={save.busy} onClick={run}>
          {picked.length ? `Import ${picked.length}` : 'Import'}
        </Button>
      </div>
    </>
  )
}

/** What a server runs or connects to, and what it needs, before it is picked. */
function Server({ server: { runs, secrets = [] }, was: offer }: { server: McpServerInput; was?: Offered }) {
  const remote = runs.kind === 'url'
  return (
    <>
      <span className="mt-1 block">{remote ? 'Agents connect to:' : 'Agents run this on your computer, with your permissions:'}</span>
      <code className="selectable my-0.5 block font-hint break-all whitespace-pre-wrap text-foreground">{runsOf(runs)}</code>
      {secrets.length > 0 && (
        <span className="block">
          Needs {remote ? (secrets.length > 1 ? 'headers' : 'the header') : secrets.length > 1 ? 'environment variables' : 'the environment variable'} {secrets.map((one) => one.name).join(', ')}.
        </span>
      )}
      {offer?.was && !offer.same && <span className="block">You already have a server named {offer.was}, so this one is added as {offer.server.name}.</span>}
    </>
  )
}

/** After an import: each new skill, or all of them as one setup, on the person's public profile. */
function Publish({ skills, servers }: { skills: MySkill[]; servers: SetupFound[] }) {
  const web = useWeb()
  // A Gateway without the catalog answers this with an error: there is then nothing to publish to.
  const profile = useQuery({ queryKey: ['skills', 'published'], queryFn: () => call('catalog.published'), retry: false })
  /** By what was published: the handle and slug of its page. */
  const [links, setLinks] = useState<Record<string, { handle: string; slug: string }>>({})
  const [open, setOpen] = useState(false)
  if (!profile.data) return null
  const done = (key: string, link: { handle: string; slug: string }) => setLinks((all) => ({ ...all, [key]: link }))
  const button = (key: string, label: string, title: string, press: () => void) => {
    const link = links[key]
    if (link && !link.handle) return <span className="text-sm text-muted-foreground">Published. Pick a handle to get its link.</span>
    if (link) {
      return (
        <Button size="sm" onClick={() => web.openSite(`/${link.handle}/${link.slug}`)}>
          On your profile
        </Button>
      )
    }
    return (
      <Button size="sm" aria-label={title} onClick={press}>
        {label}
      </Button>
    )
  }
  return (
    <>
      {skills.map((skill) => (
        <Row key={skill.id} label={skill.name}>
          {button(skill.id, 'Publish to your profile', `Publish ${skill.name} to your profile`, () =>
            confirm({
              title: `Publish ${skill.name} to your profile?`,
              body: 'Anyone with the link can view and add it. It also shows on your public profile.',
              action: 'Publish',
              run: async () => done(skill.id, await call('catalog.publish', skill)),
            }),
          )}
        </Row>
      ))}
      <Row label="Share it as one setup" hint="Your new skills and MCP servers as one link anyone can add. Values and instructions stay private.">
        {button('setup', 'Publish as a setup…', 'Publish these as one setup', () => setOpen(true))}
      </Row>
      {open && <PublishSetup skills={skills} servers={servers} close={() => setOpen(false)} published={(link) => done('setup', link)} />}
    </>
  )
}
