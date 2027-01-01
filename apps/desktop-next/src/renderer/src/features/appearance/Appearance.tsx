import { Colours } from './Colours'
import { Minus, Plus } from 'lucide-react'
import type { Theme } from '@shared/contract'
import type { ReplyStreaming } from '@shared/view-models'
import { useReduced } from '@/features/backgrounds'
import { Block, Row, Section } from '@/features/settings'
import { useTeam } from '@/features/team'
import { charsIn, customColumn, RAIL, setPinPrompt, setReduceMotion, setReplies, setSounds, setTeam, setTheme, setWidth, setWidthChars, setWidthShare, setZoom, useSettings, useSidebarOver, WIDTH_CHARS, WIDTH_SHARE, ZOOM, zoomBy } from '@/models/settings'
import { useWindowWidth } from '@/models/workbench/panel'
import { defaultInterface, leaveDefaultInterface, restoreDefaultInterface } from '@/models/interface'
import { platform } from '@/services/platform'
import { Button, Collapse, Switch } from '@/ui'
import { Range } from './Range'
import { chooseMode, type ModeId, MODES, useMode } from './modes'
import { Tiles } from '@/ui/Tiles'
import { MiniWindow, ReplyPicture, WidthPicture } from './Tiles'
import { Transparency } from './Transparency'

const THEMES: { value: Theme; label: string }[] = [
  { value: 'system', label: 'System' },
  { value: 'light', label: 'Light' },
  { value: 'dark', label: 'Dark' },
]
const REPLIES: { value: ReplyStreaming; label: string }[] = [
  { value: 'paragraph', label: 'Paragraph by paragraph' },
  { value: 'whole', label: 'All at once' },
  { value: 'word', label: 'Word by word' },
]
const WIDTHS = [
  { value: 'standard', label: 'Standard' },
  { value: 'wide', label: 'Wide' },
  { value: 'fit', label: 'Fit window' },
  { value: 'custom', label: 'Custom' },
] as const
/** The size of the app's text at zoom 1. */
const TEXT = 14

const systemReduces = typeof matchMedia === 'function' ? matchMedia('(prefers-reduced-motion: reduce)') : undefined

export function Appearance() {
  const { theme, replies, reduceMotion, pinPrompt, sounds, team } = useSettings()
  const { account } = useTeam()
  const reduced = useReduced()
  return (
    <>
      <Section>
        <Block label="Theme" anchor="theme">
          <Tiles
            label="Theme"
            value={theme}
            onPick={setTheme}
            options={THEMES.map((one) => ({ ...one, picture: one.value === 'system' ? <Halves /> : <MiniWindow scheme={one.value} /> }))}
          />
        </Block>
        {platform().has.desktop && <Transparency />}
        <TextSize />
        <Row label="Agent logos" anchor="agent-logos"><Switch label="Agent logos" checked={useSettings((s) => s.agentLogos)} onCheckedChange={(agentLogos) => useSettings.setState({ agentLogos })} /></Row>
      </Section>
      <Colours />
      <WorkMode />
      <Section title="Conversation">
        <Width />
        <Block label="Reply streaming" anchor="replies">
          <Tiles low label="Reply streaming" value={replies} onPick={setReplies} options={REPLIES.map((one) => ({ ...one, picture: <ReplyPicture mode={one.value} /> }))} />
        </Block>
        <Row label="Pin the prompt while scrolling" anchor="pin-prompt" hint="Keeps your message visible above the answer.">
          <Switch label="Pin the prompt while scrolling" checked={pinPrompt} onCheckedChange={setPinPrompt} />
        </Row>
      </Section>
      <Section>
        <Row label="Reduce motion" anchor="motion" hint={systemReduces?.matches ? 'Also turned on in your system settings.' : undefined}>
          <Switch label="Reduce motion" checked={reduceMotion} onCheckedChange={setReduceMotion} />
        </Row>
        <Row label="Sounds" anchor="sounds" hint={reduced ? 'Off while motion is reduced.' : 'When you send, get an answer, or receive a DM or mention.'}>
          <Switch label="Sounds" disabled={reduced} checked={sounds && !reduced} onCheckedChange={setSounds} />
        </Row>
        {account && (
          <Row label="Show team in sidebar" anchor="team">
            <Switch label="Show team in sidebar" checked={team} onCheckedChange={setTeam} />
          </Row>
        )}
      </Section>
      <Section>
        <Row
          label="Default interface"
          anchor="default-interface"
          hint={defaultInterface ? "Nexus doesn't use your colors, layout or background until you reopen it normally." : 'Use the Nexus colors, layout and background on this device. Your themes stay in your account.'}
        >
          {defaultInterface && (
            <Button size="sm" variant="ghost" onClick={leaveDefaultInterface}>
              Reopen normally
            </Button>
          )}
          <Button size="sm" onClick={restoreDefaultInterface}>
            Restore
          </Button>
        </Row>
      </Section>
    </>
  )
}

/** Light and dark, each a half of one window. */
const Halves = () => (
  <>
    <MiniWindow scheme="light" />
    <span className="absolute inset-0 flex [clip-path:polygon(58%_0,100%_0,100%_100%,42%_100%)]">
      <MiniWindow scheme="dark" />
    </span>
  </>
)

const MODE_TILES = [
  { value: 'none' as const, label: 'None', picture: <MiniWindow /> },
  ...(Object.keys(MODES) as ModeId[]).map((value) => ({ value, label: MODES[value].label, picture: <MiniWindow /> })),
]

/** A layout and a background for a way of working. Hidden tools stay in the palette's search. */
function WorkMode() {
  const mode = useMode((s) => s.mode)
  return (
    <Section>
      <Block
        label="Work mode"
        anchor="work-mode"
        hint={mode ? MODES[mode].about : 'Fit the layout and background to a way of working. Your colors stay the same.'}
      >
        <Tiles low label="Work mode" value={mode ?? 'none'} onPick={chooseMode} options={MODE_TILES} />
      </Block>
    </Section>
  )
}

function TextSize() {
  const zoom = useSettings((s) => s.zoom)
  return (
    <Row label="Text size" anchor="text-size" hint="Changes the size of everything in the window.">
      {zoom !== 1 && (
        <Button size="sm" variant="ghost" onClick={() => setZoom(1)}>
          Reset
        </Button>
      )}
      <Button size="sm" aria-label="Smaller" disabled={zoom <= ZOOM.min} icon={Minus} onClick={() => zoomBy(-1)} />
      <span role="status" className="min-w-12 text-center text-sm text-foreground tabular-nums">
        {Number((TEXT * zoom).toFixed(1))} px
      </span>
      <Button size="sm" aria-label="Larger" disabled={zoom >= ZOOM.max} icon={Plus} onClick={() => zoomBy(1)} />
    </Row>
  )
}

function Width() {
  const { width, widthShare, widthChars, sidebar, sidebarWidth } = useSettings()
  const windowWidth = useWindowWidth()
  const room = useSidebarOver() ? windowWidth : windowWidth - (sidebar ? sidebarWidth : RAIL) - 8
  const column = customColumn(room, widthShare, widthChars)
  return (
    <Block label="Conversation width" anchor="width">
      <Tiles low label="Conversation width" value={width} onPick={setWidth} options={WIDTHS.map((one) => ({ ...one, picture: <WidthPicture width={one.value} /> }))} />
      <Collapse open={width === 'custom'}>
        <div className="flex flex-col gap-1 pt-3">
          <Range label="Share of the window" value={widthShare} shown={`${widthShare}%`} {...WIDTH_SHARE} onChange={setWidthShare} />
          <Range label="Maximum characters" value={widthChars} shown={String(widthChars)} {...WIDTH_CHARS} onChange={setWidthChars} />
          <p className="text-xs text-muted-foreground tabular-nums">
            In this window: column {column} px, about {charsIn(column)} characters a line.
          </p>
        </div>
      </Collapse>
    </Block>
  )
}
