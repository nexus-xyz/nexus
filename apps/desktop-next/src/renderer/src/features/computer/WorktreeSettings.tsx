import { useState } from 'react'
import { Loaded, More, Row, SaveButton, Section, Status } from '@/features/settings'
import { foldersOf, useEngineSettings, useOffered } from '@/models/engineSettings'
import { failed } from '@/models/notices'
import { call, platform } from '@/services/platform'
import { Button, Input } from '@/ui'
import type { DesktopData } from '@shared/contract'
import type { WorktreeSettings } from '@shared/nexus-kit/protocol/types'
import { SelectRow, SwitchRow, useChange } from './EngineSettings'
import { idleChoices } from './words'

const HOLDS = ['worktrees', 'reviews', 'branch-names']
const Path = ({ children }: { children: string }) => <span className="selectable font-hint break-all">{children}</span>
const show = (path: string) => void call('app.showInFolder', { path }).catch(failed("Couldn't open the folder"))

/** Where worktrees go and what their branches are called, behind `More options`. */
export function WorktreeFolders({ data }: { data: DesktopData }) {
  const settings = useEngineSettings()
  if (!useOffered('engineSettings')) return <ReadOnly data={data} />
  return (
    <More holds={HOLDS}>
      <Loaded query={settings} what="the settings of worktrees">
        {({ worktrees }) => <Fields now={worktrees} data={data} />}
      </Loaded>
    </More>
  )
}

/** When Nexus removes a worktree by itself. The background service does it, a minute after it starts and then every hour. */
export function Cleanup({ data }: { data: DesktopData }) {
  const settings = useEngineSettings()
  const offered = useOffered('engineSettings')
  const { cleanup } = data
  return (
    <Section title="Worktree cleanup" foot="Nexus removes a worktree in these cases, but only if no work would be lost. The branch is kept." anchor="cleanup">
      {offered ? (
        <Loaded query={settings} what="the worktree cleanup">
          {({ worktrees: { cleanup } }) => (
            <>
              <SwitchRow label="Pull request merged" on={cleanup.merged} change={(merged) => ({ worktrees: { cleanup: { merged } } })} />
              <SwitchRow label="Session archived" on={cleanup.archived} change={(archived) => ({ worktrees: { cleanup: { archived } } })} />
              <SelectRow label="Session idle" value={String(cleanup.idleDays ?? 0)} options={idleChoices(cleanup.idleDays ?? undefined)} change={(days) => ({ worktrees: { cleanup: { idleDays: Number(days) } } })} />
            </>
          )}
        </Loaded>
      ) : (
        <>
          <OnOff label="Pull request merged" on={cleanup.merged} />
          <OnOff label="Session archived" on={cleanup.archived} />
          <OnOff label="Session idle" on={!!cleanup.idleDays} {...(cleanup.idleDays && { say: `After ${cleanup.idleDays} days` })} />
        </>
      )}
    </Section>
  )
}
const OnOff = ({ label, on, say }: { label: string; on: boolean; say?: string }) => (
  <Row label={label}>
    <Status tone={on ? 'good' : 'quiet'}>{say ?? (on ? 'On' : 'Off')}</Status>
  </Row>
)

function Fields({ now, data }: { now: WorktreeSettings; data: DesktopData }) {
  const { folder, reviews } = foldersOf(now, data.usualFolders)
  return (
    <>
      <FolderRow anchor="worktrees" label="Worktree folder" now={folder} usual={data.usualFolders.worktrees} change="folder" />
      <FolderRow anchor="reviews" label="Review folder" now={reviews} usual={data.usualFolders.reviews} change="reviews" />
      <Prefix saved={now.branchPrefix} />
    </>
  )
}

function FolderRow({ label, anchor, now, usual, change }: { label: string; anchor: string; now: { path: string; chosen: boolean }; usual: string; change: 'folder' | 'reviews' }) {
  const save = useChange()
  const { folderPicker, revealInFolder } = platform().has
  const set = (path: string) => void save.change({ worktrees: { [change]: path } }, 'New worktrees go to this folder. The ones you have stay where they are.')
  const pick = async () => {
    const path = await call('app.pickFolder')
    if (path && path !== now.path) set(path)
  }
  return (
    <Row label={label} anchor={anchor} hint={<Path>{now.path}</Path>}>
      {save.status}
      {now.chosen && (
        <Button size="sm" variant="ghost" aria-label={`Reset the ${label.toLowerCase()}`} disabled={save.busy} onClick={() => set(usual)}>
          Reset
        </Button>
      )}
      {revealInFolder && (
        <Button size="sm" aria-label={`Show the ${label.toLowerCase()}`} onClick={() => show(now.path)}>
          Show
        </Button>
      )}
      {folderPicker && (
        <Button size="sm" aria-label={`Change the ${label.toLowerCase()}`} disabled={save.busy} onClick={() => void pick().catch(failed("Couldn't change the folder"))}>
          Change…
        </Button>
      )}
    </Row>
  )
}

function Prefix({ saved }: { saved: string }) {
  const save = useChange()
  const [typed, setTyped] = useState<string>()
  const prefix = (typed ?? saved).trim()
  const send = async () => {
    if (prefix === saved || save.busy) return
    if (await save.change({ worktrees: { branchPrefix: prefix } })) setTyped((now) => now === typed ? undefined : now)
  }
  return (
    <Row label="Branch name prefix" anchor="branch-names" hint={<>Example: <span className="font-hint break-all">{prefix}fix-the-login-bug</span></>}>
      {save.status}
      <SaveButton changed={prefix !== saved} disabled={save.busy} onClick={send} />
      <Input aria-label="Branch name prefix" value={typed ?? saved} placeholder="None" spellCheck={false} onChange={(e) => setTyped(e.target.value)} onKeyDown={(e) => e.key === 'Enter' && send()} className="w-40 font-hint" />
    </Row>
  )
}

/** With an engine that cannot change them: as the settings file has them. */
const ReadOnly = ({ data }: { data: DesktopData }) => (
  <More holds={HOLDS}>
    <Row label="Worktree folder" anchor="worktrees" hint={<Path>{data.worktreesDir}</Path>}>
      {platform().has.revealInFolder && (
        <Button size="sm" onClick={() => show(data.worktreesDir)}>
          Show
        </Button>
      )}
    </Row>
    <Row label="Review folder" anchor="reviews" hint={<Path>{data.reviewsDir}</Path>} />
    <Row label="Branch name prefix" anchor="branch-names">
      <span className="selectable font-hint text-sm text-muted-foreground">{data.branchPrefix || 'None'}</span>
    </Row>
  </More>
)
