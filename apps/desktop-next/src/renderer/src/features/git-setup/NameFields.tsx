import { useState } from 'react'
import { useMutation } from '@tanstack/react-query'
import { sayError } from '@/models/workbench/server'
import { saveName } from '@/models/workbench/gitSetup'
import { FieldLabel, Input } from '@/ui'

/** The name and email that a commit needs. `saved` goes on with what git refused. */
export function useName(session: string, saved: () => void) {
  const [name, setName] = useState('')
  const [email, setEmail] = useState('')
  const save = useMutation({ mutationFn: () => saveName(session, name, email), onSuccess: saved })
  const ready = !!name.trim() && email.includes('@') && !save.isPending
  return { name, setName, email, setEmail, ready, saving: save.isPending, error: save.error, save: () => ready && save.mutate() }
}

export function NameFields({ of }: { of: ReturnType<typeof useName> }) {
  const enter = { onKeyDown: (e: React.KeyboardEvent) => void (e.key === 'Enter' && !e.nativeEvent.isComposing && (e.preventDefault(), of.save())) }
  return (
    <>
      <FieldLabel label="Name">
        <Input autoFocus autoComplete="name" value={of.name} onChange={(e) => of.setName(e.target.value)} {...enter} />
      </FieldLabel>
      <FieldLabel label="Email">
        <Input type="email" autoComplete="email" placeholder="you@example.com" value={of.email} onChange={(e) => of.setEmail(e.target.value)} {...enter} />
      </FieldLabel>
      <p className="text-xs text-muted-foreground">Saved for every Git repository on this session&apos;s computer that has no name of its own.</p>
      {of.error && (
        <p role="alert" className="selectable text-sm text-destructive">
          {sayError(of.error)}
        </p>
      )}
    </>
  )
}
