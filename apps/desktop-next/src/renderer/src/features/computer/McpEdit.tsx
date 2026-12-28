import { Plus, X } from 'lucide-react'
import { type FormEvent, useId, useRef, useState } from 'react'
import { FormRow, useSave } from '@/features/settings'
import { changeMcpServer, serverOf } from '@/models/mcpServers'
import { Button, Dialog, IconButton, Input, Segmented, Textarea } from '@/ui'
import type { McpServer } from '@shared/nexus-kit/protocol/types'

type Kind = McpServer['runs']['kind']
interface Secret {
  id: number
  name: string
  /** The name its saved value has. */
  saved?: string
}

/** Adds a server, or changes `server`. A value lives in its field alone, not in state or a cache, and is gone with it. */
export function McpEdit({ server, close }: { server?: McpServer; close(): void }) {
  const form = useId()
  const { save, busy, error } = useSave()
  const [name, setName] = useState(server?.name ?? '')
  const [kind, setKind] = useState<Kind>(server?.runs.kind ?? 'command')
  const [command, setCommand] = useState(server?.runs.kind === 'command' ? server.runs.command : '')
  const [args, setArgs] = useState(server?.runs.kind === 'command' ? (server.runs.args ?? []).join('\n') : '')
  const [url, setUrl] = useState(server?.runs.kind === 'url' ? server.runs.url : '')
  const [secrets, setSecrets] = useState<Secret[]>(() => (server?.secrets ?? []).map((one, id) => ({ id, name: one.name, ...(one.saved && { saved: one.name }) })))
  const next = useRef(secrets.length)
  const values = useRef(new Map<number, HTMLInputElement>())

  const remote = kind === 'url'
  const what = remote ? 'header' : 'variable'
  const ready = !!name.trim() && !!(remote ? url : command).trim()
  // Saved values belong to the name.
  const renamed = !!server && name.trim() !== server.name
  const kept = (one: Secret) => !renamed && one.saved !== undefined && one.saved === one.name.trim()

  const send = async (event: FormEvent) => {
    event.preventDefault()
    if (!ready || busy) return
    const input = serverOf({ name, remote, command, args, url, secrets: secrets.map((one) => ({ name: one.name, value: values.current.get(one.id)?.value ?? '' })) })
    if (await save(() => changeMcpServer(server ? { kind: 'replace', name: server.name, server: input } : { kind: 'add', server: input }))) close()
  }
  return (
    <Dialog
      open
      onOpenChange={(open) => !open && !busy && close()}
      title={server ? 'Edit MCP server' : 'Add MCP server'}
      cancel="Cancel"
      className="w-[min(520px,calc(100vw-32px))]"
      footer={
        <Button type="submit" form={form} variant="primary" loading={busy} disabled={!ready}>
          {server ? 'Save' : 'Add server'}
        </Button>
      }
    >
      <form id={form} onSubmit={(event) => void send(event)}>
        <Segmented<Kind>
          label="Type"
          className="mb-1 w-full *:flex-1"
          value={kind}
          onValueChange={setKind}
          options={[
            { value: 'command', label: 'Command' },
            { value: 'url', label: 'URL' },
          ]}
        />
        <FormRow label="Name">{(id) => <Input id={id} autoFocus={!server} value={name} onChange={(e) => setName(e.target.value)} placeholder="linear" spellCheck={false} autoComplete="off" />}</FormRow>
        {remote ? (
          <FormRow label="URL">{(id) => <Input id={id} value={url} onChange={(e) => setUrl(e.target.value)} placeholder="https://mcp.example.com/mcp" spellCheck={false} autoComplete="off" className="font-hint" />}</FormRow>
        ) : (
          <>
            <FormRow label="Command" hint="It runs as you, with your permissions.">
              {(id) => <Input id={id} value={command} onChange={(e) => setCommand(e.target.value)} placeholder="npx" spellCheck={false} autoComplete="off" className="font-hint" />}
            </FormRow>
            <FormRow label="Arguments">{(id) => <Textarea id={id} value={args} onChange={(e) => setArgs(e.target.value)} placeholder="One argument per line" spellCheck={false} className="min-h-16 font-hint" />}</FormRow>
          </>
        )}
        <fieldset className="flex flex-col gap-2 py-3">
          <legend className="float-left mb-0.5 text-sm font-medium text-foreground">{remote ? 'Headers' : 'Environment variables'}</legend>
          {secrets.map((one) => (
            <div key={one.id} className="flex items-center gap-2">
              <Input
                aria-label={`Name of the ${what}`}
                autoFocus={!one.name}
                value={one.name}
                onChange={(e) => setSecrets(secrets.map((each) => (each.id === one.id ? { ...each, name: e.target.value } : each)))}
                placeholder={remote ? 'Authorization' : 'API_KEY'}
                spellCheck={false}
                autoComplete="off"
                className="min-w-0 flex-1 font-hint"
              />
              <Input
                aria-label={`Value of ${one.name || `the ${what}`}`}
                ref={(field) => void (field ? values.current.set(one.id, field) : values.current.delete(one.id))}
                type="password"
                autoComplete="off"
                spellCheck={false}
                placeholder={kept(one) ? 'Saved' : one.saved !== undefined ? 'Enter it again' : 'Paste the value'}
                className="min-w-0 flex-1"
              />
              <IconButton icon={X} type="button" label={`Remove ${one.name || `the ${what}`}`} onClick={() => setSecrets(secrets.filter((each) => each.id !== one.id))} />
            </div>
          ))}
          <Button size="sm" type="button" icon={Plus} className="self-start" onClick={() => setSecrets([...secrets, { id: next.current++, name: '' }])}>
            Add {what}
          </Button>
          {secrets.length > 0 && <p className="text-xs text-pretty text-muted-foreground">{secrets.some(kept) ? 'Leave a saved value empty to keep it. ' : ''}Nexus never shows a saved value. The agent, and the commands it runs, can read it.</p>}
        </fieldset>
        {error && (
          <p role="alert" className="text-sm text-destructive">
            Not saved. {error}
          </p>
        )}
      </form>
    </Dialog>
  )
}
