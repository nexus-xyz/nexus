import { Row } from '@/features/settings'
import { cancelSignInOnceMore, signInOnceMore, useSigningInAgain } from '@/models/sessions'
import { Button } from '@/ui'

/** A sign-in from before Nexus recorded the app. */
export function SignInAgain() {
  const signs = useSigningInAgain()
  return (
    <Row
      label="Sign in to Nexus again"
      hint={signs ? 'Continue in your browser. If nothing opened, cancel and try again.' : "Once, to use your plans in the cloud. Your sessions on this computer aren't affected."}
    >
      {signs && (
        <Button size="sm" variant="ghost" onClick={cancelSignInOnceMore}>
          Cancel
        </Button>
      )}
      <Button size="sm" loading={signs} onClick={() => void signInOnceMore()}>
        Sign in again
      </Button>
    </Row>
  )
}
