import { useQuery } from '@tanstack/react-query'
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
const base64 = (bytes: Uint8Array) => {
  let letters = ''
  for (const byte of bytes) letters += String.fromCharCode(byte)
  return btoa(letters)
}
const inBytes = (text: string) => new TextEncoder().encode(text)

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
      return (await call('app.saveFile', { name, data: base64(inBytes(await source())) })) ? `Saved ${name}.` : undefined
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
      {format === 'sheet' && <SheetFiles page={page} busy={state.busy} run={run} />}
      {(files.length > 0 || format === 'sheet') && <hr className="my-2 border-border" />}
      <button type="button" className={row} disabled={state.busy} onClick={() => void run('Copying…', async () => (await navigator.clipboard.writeText(await source()), 'Source copied.'))}>
        <Words label="Copy source" detail={format === 'md' ? 'The text as Markdown' : format === 'sheet' ? 'The cells as JSON' : 'The code of the page'} />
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

/** A sheet as a workbook, or one of its tabs as a CSV file. */
function SheetFiles({ page: { id, title, version }, busy, run }: { page: Exported; busy?: boolean; run(words: string, make: () => Promise<string | undefined>): Promise<void> }) {
  const read = useQuery({
    queryKey: ['library', 'cells', id, version],
    queryFn: async () => {
      const [{ parseSheet }, text] = await Promise.all([import('@shared/nexus-kit/sheet'), call('pages.source', { id, version })])
      const found = parseSheet(text)
      if ('problem' in found) throw new Error("This sheet couldn't be read.")
      return found.sheet
    },
  })
  const sheet = read.data
  const save = async (name: string, data: Uint8Array, notes: readonly string[] = []) => ((await call('app.saveFile', { name, data: base64(data) })) ? [`Saved ${name}.`, ...notes].join(' ') : undefined)
  const excel = () =>
    void run('Exporting…', async () => {
      const { data, notes } = await (await import('./sheet-files')).writeXlsx(sheet!)
      return save(fileName(title, 'xlsx'), data, notes)
    })
  const csv = (at: number) =>
    void run('Exporting…', async () => {
      const tab = sheet!.tabs[at]!
      return save(fileName(sheet!.tabs.length > 1 ? `${title} ${tab.name}` : title, 'csv'), inBytes((await import('./sheet-files')).writeCsv(sheet!, tab)))
    })
  if (read.error)
    return (
      <p role="alert" className="py-1.5 text-sm text-destructive">
        {read.error.message}
      </p>
    )
  const off = busy || !sheet
  const several = (sheet?.tabs.length ?? 1) > 1
  const asCsv = <Words label="CSV" detail={several ? 'Choose a tab' : 'The cells as they show, for any app'} />
  return (
    <>
      <button type="button" className={row} disabled={off} onClick={excel}>
        <Words label="Excel" detail="Every tab, with formulas and formats" />
      </button>
      {several ? (
        <Menu>
          <MenuTrigger asChild>
            <button type="button" className={row} disabled={off}>
              {asCsv}
            </button>
          </MenuTrigger>
          <MenuContent width={260}>
            {sheet!.tabs.map(({ id: tab, name }, at) => (
              <MenuItem key={tab} onSelect={() => csv(at)}>
                {name}
              </MenuItem>
            ))}
          </MenuContent>
        </Menu>
      ) : (
        <button type="button" className={row} disabled={off} onClick={() => csv(0)}>
          {asCsv}
        </button>
      )}
    </>
  )
}

const Words = ({ label, detail }: { label: string; detail: string }) => (
  <>
    <span className="text-sm text-foreground">{label}</span>
    <span className="text-xs text-muted-foreground">{detail}</span>
  </>
)
