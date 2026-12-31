import { expect, test } from 'vitest'
import { withoutSecrets } from './stripeSecrets'

const at = (query: string) => `https://nexus.example/acme/settings/billing${query}#plan`

test("the bank's secrets leave the address, and what Billing reads stays", () => {
  expect(withoutSecrets(at('?confirmed=1&payment_intent=pi_1&payment_intent_client_secret=s&redirect_status=failed'))).toBe(at('?confirmed=1&redirect_status=failed'))
  expect(withoutSecrets(at('?setup_intent=s&setup_intent_client_secret=s'))).toBe(at(''))
  expect(withoutSecrets(at('?checkout=plan&session_id=cs_1'))).toBe(at('?checkout=plan&session_id=cs_1'))
})
