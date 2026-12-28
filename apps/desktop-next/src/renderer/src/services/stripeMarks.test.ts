import { expect, test } from 'vitest'
import { readMarks } from './stripeMarks'

const at = (query: string) => `https://nexus.example/acme/settings/billing${query}#plan`

test("Stripe's marks and the bank's secret leave the address, and the rest stays", () => {
  expect(readMarks(at('?checkout=credits&session_id=cs_1&keep=1'))).toEqual({ mark: 'done', clean: at('?keep=1') })
  expect(readMarks(at('?checkout=plan_cancelled&session_id=cs_1'))).toEqual({ mark: 'left', clean: at('') })
  expect(readMarks(at('?confirmed=1&payment_intent=pi_1&payment_intent_client_secret=pi_1_secret_2&redirect_status=failed'))).toEqual({ mark: 'done', clean: at('') })
})

test('a secret leaves even without a mark, and an address with neither is left as it is', () => {
  expect(readMarks(at('?setup_intent_client_secret=s'))).toEqual({ mark: undefined, clean: at('') })
  expect(readMarks(at('?checkout=other&session_id=cs_1'))).toEqual({ mark: undefined, clean: at('?checkout=other&session_id=cs_1') })
})
