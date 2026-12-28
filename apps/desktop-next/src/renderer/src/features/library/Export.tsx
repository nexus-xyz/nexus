import { useState } from 'react'
import { call } from '@/services/platform'
import { Menu, MenuContent, MenuItem, MenuTrigger } from '@/ui'
import { type Choice, choicesOf, fileName, savedWords, sourceEnd, type Units } from './exports'

/** The page to share or to save, at the version on screen. */
export interface Exported {
  id: string
  title: string
  format: string
  version: number
  units?: Units
}

const row = 'transition-state -mx-2 flex w-[calc(100%+16px)] flex-col rounded-control px-2 py-1.5 text-left hover:bg-hover active:bg-pressed disabled:opacity-45'
const base64 = (text: string) => {
  let bytes = ''
  for (const byte of new TextEncoder().encode(text)) bytes += String.fromCharCode(byte)
  return btoa(bytes)
}

/** A page as a file of the kind the person picks, where they say. */
export function Export({ page }: { page: Exported }) {
  const { id, title, format, version, units } = page
  const [state, setState] = useState<{ busy?: boolean; words?: string; failed?: boolean }>({})
  const run = async (words: string, make: () => Promise<string | undefined>) => {
    setState({ busy: true, words })
    try {
      setState({ words: await make() })
    } catch (error) {
      setState({ failed: true, words: (error as Error).message })
    }
  }
  const save = (choice: Choice, name?: string, at?: number) =>
    void run(`Exporting ${name ? `${name} as ` : ''}${choice.label}…`, async () => {
      // A deck's slides may share a title: they go by number.
      const file = await call('pages.export', { id, format: choice.format, version, scale: choice.scale, board: name && units?.kind === 'slides' ? String(at! + 1) : name })
      const to = file.name || fileName(name ? `${title} ${name}` : title, choice.format)
      return (await call('app.saveFile', { name: to, data: file.data })) ? savedWords(to, file.missing, units) : undefined
    })
  const source = () => call('pages.source', { id, version })
  const download = () =>
    void run('Exporting…', async () => {
      const name = fileName(title, sourceEnd(format))
      return (await call('app.saveFile', { name, data: base64(await source()) })) ? `Saved ${name}.` : undefined
    })
  const files = choicesOf(format, units)
  return (
    <div className="flex flex-col">
      {files.map((choice) => {
        const words = <Words label={choice.label} detail={choice.detail} />
        if (!choice.each)
          return (
            <button key={choice.label} type="button" className={row} disabled={state.busy} onClick={() => save(choice)}>
              {words}
            </button>
          )
        return (
          <Menu key={choice.label}>
            <MenuTrigger asChild>
              <button type="button" className={row} disabled={state.busy}>
                {words}
              </button>
            </MenuTrigger>
            <MenuContent width={260}>
              {choice.each.map((name, at) => (
                <MenuItem key={at} onSelect={() => save(choice, name, at)}>
                  {units?.kind === 'slides' ? `${at + 1}. ${name}` : name}
                </MenuItem>
              ))}
            </MenuContent>
          </Menu>
        )
      })}
      {files.length > 0 && <hr className="my-2 border-border" />}
      <button type="button" className={row} disabled={state.busy} onClick={() => void run('Copying…', async () => (await navigator.clipboard.writeText(await source()), 'Source copied.'))}>
        <Words label="Copy source" detail={format === 'md' ? 'The text as Markdown' : 'The code of the page'} />
      </button>
      <button type="button" className={row} disabled={state.busy} onClick={download}>
        <Words label="Download source" detail="The source as a file" />
      </button>
      {state.words && (
        <p role={state.failed ? 'alert' : 'status'} className={state.failed ? 'pt-2 text-sm text-destructive' : 'pt-2 text-sm text-muted-foreground'}>
          {state.words}
        </p>
      )}
    </div>
  )
}

const Words = ({ label, detail }: { label: string; detail: string }) => (
  <>
    <span className="text-sm text-foreground">{label}</span>
    <span className="text-xs text-muted-foreground">{detail}</span>
  </>
)
