import { Suspense } from 'react'
import { NeedsAccount } from '@/features/needs-account'
import { Section } from '@/features/settings'
import { useAccess } from '@/models/access'
import { Github } from './Github'
import { LocalRunner } from './LocalRunner'
import { Now } from './Now'
import { OwnClouds } from './OwnClouds'
import { PlansRow } from './PlansRow'

export function CloudMachines() {
  const access = useAccess()
  if (!access.signedIn) return <NeedsAccount what="cloud" />
  return (
    <>
      <Now />
      <Section title="Set up" anchor="setup">
        <Github />
        <PlansRow />
        <LocalRunner />
      </Section>
      <Suspense>
        <OwnClouds scope="me" />
      </Suspense>
    </>
  )
}
