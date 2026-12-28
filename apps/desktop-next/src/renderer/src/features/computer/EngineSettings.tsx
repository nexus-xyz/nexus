import type { UseQueryResult } from '@tanstack/react-query'
import type { ReactNode } from 'react'
import { Loaded, Row, useSave, Waiting } from '@/features/settings'
import { useConnection } from '@/models/connection'
import { type Change, changeEngineSettings, KEY, useEngineSettings, useOffered } from '@/models/engineSettings'
import { Select, type SelectOption, Switch } from '@/ui'
import type { EngineSettings as Settings, Feature } from '@shared/nexus-kit/protocol/types'

// The parts of a page whose settings the background service keeps (models/engineSettings.ts).

/** What the service answers, once it is here. `old`: what the page shows of an engine that cannot say or change it. */
export function Kept<T>({ feature, query, what, old, children }: { feature: Feature; query: UseQueryResult<T>; what: string; old: ReactNode; children(answer: T): ReactNode }) {
  const offered = useOffered(feature)
  const state = useConnection((s) => s.state)
  if (offered)
    return (
      <Loaded query={query} what={what}>
        {children}
      </Loaded>
    )
  if (offered === undefined && (state === 'starting' || state === 'ready')) return <Waiting what={what} />
  return old
}

export const EngineSettings = (props: { what: string; old: ReactNode; children(settings: Settings): ReactNode }) => <Kept feature="engineSettings" query={useEngineSettings()} {...props} />

export const useChange = () => {
  const { save, ...rest } = useSave(KEY)
  return { ...rest, change: (change: Change, done?: string) => save(() => changeEngineSettings(change), done) }
}

interface Setting {
  label: string
  hint?: ReactNode
  anchor?: string
  lock?: string | boolean
  lead?: ReactNode
  nested?: boolean
}

export function SwitchRow({ on, change, label, ...row }: Setting & { on: boolean; change(on: boolean): Change }) {
  const save = useChange()
  return (
    <Row label={label} {...row}>
      {save.status}
      <Switch label={label} checked={on} disabled={save.busy} onCheckedChange={(next) => void save.change(change(next))} />
    </Row>
  )
}

export function SelectRow<V extends string>({ value, options, change, label, ...row }: Setting & { value: V; options: SelectOption<V>[]; change(value: V): Change }) {
  const save = useChange()
  return (
    <Row label={label} {...row}>
      {save.status}
      <Select label={label} value={value} disabled={save.busy} options={options} onValueChange={(next) => void save.change(change(next))} />
    </Row>
  )
}
