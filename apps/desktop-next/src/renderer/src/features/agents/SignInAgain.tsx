import { useState } from 'react'
import { Row } from '@/features/settings'
import { failed } from '@/models/notices'
import { signInOnceMore } from '@/models/sessions'
import { Button } from '@/ui'

/** A sign-in from before Nexus recorded the app. */
export function SignInAgain() {
  const [signs, setSigns] = useState(false)
  return (
    <Row label="Sign in to Nexus again" hint="Once, to use your plans in the cloud. Your sessions on this computer aren't affected.">
      <Button size="sm" loading={signs} onClick={() => (setSigns(true), void signInOnceMore().catch(failed("Couldn't sign in")).finally(() => setSigns(false)))}>
        Sign in again
      </Button>
    </Row>
  )
}
