import { useState } from 'react'
import { call, platform } from '@/services/platform'
import { Select } from '@/ui'
import { type Choice, ofFolder, PICK } from './places'

/** Chooses where notes are for. `choices` is asked with the folder that the person picked. */
export function Place({ label, value, choices, onPick }: { label: string; value: Choice; choices(picked?: string): Choice[]; onPick(choice: Choice): void }) {
  const [picked, setPicked] = useState<string>()
  const all = choices(picked)
  const pick = async (next: string) => {
    if (next !== PICK) return onPick(all.find((one) => one.value === next) ?? value)
    const folder = await call('app.pickFolder')
    if (!folder) return
    setPicked(folder)
    onPick(choices(folder).find((one) => one.folder === folder) ?? ofFolder(folder))
  }
  return (
    <div className="flex items-center justify-between gap-4 text-sm">
      <span className="text-muted-foreground">{label}</span>
      <Select
        label={label}
        className="max-w-64"
        value={value.value}
        placeholder="Choose a place"
        options={[...all.map(({ value, label }) => ({ value, label })), ...(platform().has.folderPicker ? [{ value: PICK, label: 'Choose a folder…' }] : [])]}
        onValueChange={(next) => void pick(next)}
      />
    </div>
  )
}
