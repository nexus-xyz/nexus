import { expect, test } from 'vitest'
import { canPass, coveredOf, stopOf } from './stop'

test('reads the refusals that money explains', () => {
  expect(stopOf("The organization's budget is used up. Calls resume Jan 1.", 'Acme')).toMatchObject({ what: "Acme's budget is used up.", why: 'Calls resume Jan 1.' })
  expect(stopOf("Your monthly limit doesn't cover this call.", 'Acme')?.what).toBe("Your monthly limit in Acme doesn't cover this call.")
  expect(stopOf("Your Nexus credits don't cover this call.", '')?.what).toBe("Your organization's Nexus credits don't cover this call.")
  expect(stopOf('No Anthropic key for this organization yet.', 'Acme')?.ask).toContain('nexus keys add anthropic')
  expect(stopOf("The model didn't answer. Try again in a moment.", 'Acme')).toBeUndefined()
})

test('says what the Free plan does not cover now', () => {
  const stop = (text: string) => stopOf(`API Error: 402 ${text}`, 'Acme')
  expect(stop('the Free plan pays for open models: pick deepseek-v4.1-flash or glm-5.3, or get a plan')).toMatchObject({ what: 'The Free plan covers open models.', why: 'Use DeepSeek V4.1 Flash or GLM-5.3.', fix: { section: 'billing' } })
  expect(stop("this month's free amount is used: pick deepseek-v4.1-flash, which goes on slower, or wait until 2027-02-01")).toMatchObject({ what: "This month's free use is used up.", why: 'DeepSeek V4.1 Flash still works, slower.' })
  expect(stop('full speed on the Free plan is paused for everybody until 2027-02-01: pick deepseek-v4.1-flash, which goes on slower')?.what).toBe('Free use at full speed is paused for everyone until Feb 1.')
  expect(stop('the Free plan now runs one session at a time, and another one is running: try again when it finishes')?.what).toBe('Free use now runs one session at a time, and another one is running.')
  expect(stop("today's free amount is used: it is back at 2027-01-02T00:00:00.000Z")?.what).toBe("Today's free use is used up.")
  expect(stop("this conversation is too long for what is left of today's free amount: start a new one, or wait until 2027-01-02T00:00:00.000Z")).toMatchObject({ what: "This conversation is too long for what's left of today's free use.", why: 'Start a new one, or continue tomorrow.', fresh: true })
})

test('offers the same message again only where it can pass', () => {
  const stop = (text: string) => stopOf(`API Error: 402 ${text}`, 'Acme')!
  const [now, opus, deepseek] = [Date.parse('2026-12-31T12:00:00Z'), 'anthropic/claude-opus-5.6', 'deepseek/deepseek-v4.1-flash']
  const month = stop("this month's free amount is used: pick deepseek-v4.1-flash, which goes on slower, or wait until 2027-02-01")
  expect([canPass(month, opus, now), canPass(month, deepseek, now), canPass(month, 'glm-5.3', now), canPass(month, opus, Date.parse('2027-02-01'))]).toEqual([false, true, false, true])
  const models = stop('the Free plan pays for open models: pick deepseek-v4.1-flash or glm-5.3, or get a plan')
  expect([canPass(models, opus, now), canPass(models, 'zai/glm-5.3', now)]).toEqual([false, true])
  expect(coveredOf(models, [opus, 'zai/glm-5.3', deepseek])).toEqual([{ value: deepseek, name: 'DeepSeek V4.1 Flash' }, { value: 'zai/glm-5.3', name: 'GLM-5.3' }])
  const day = stop("today's free amount is used: it is back at 2027-01-01T00:00:00.000Z")
  expect([canPass(day, deepseek, now), canPass(day, deepseek, Date.parse('2027-01-01T08:00:00Z'))]).toEqual([false, true])
  const long = stop("this conversation is too long for what is left of today's free amount: start a new one, or wait until 2027-01-01T00:00:00.000Z")
  expect([canPass(long, deepseek, now), canPass(long, deepseek, Date.parse('2027-01-01T08:00:00Z'))]).toEqual([false, true])
  expect(canPass(stop('the Free plan now runs one session at a time, and another one is running: try again when it finishes'), deepseek, now)).toBe(true)
})

/** Gateway's words as they are. */
test('reads what an agent passes on as it is', () => {
  const seen = 'API Error: 402 person limit: this call may cost up to $3.104000, and $1.250000 of your $5.00 monthly limit is left (set for you); it resets on 2027-01-01 (UTC)'
  expect(stopOf(seen, 'Acme')).toMatchObject({
    what: 'This model may need up to $3.11 for one message. You have $1.25 of your $5 monthly limit left.',
    why: 'It resets Jan 1.',
    smaller: true,
    fix: { label: 'Raise limit', section: 'usage-limits' },
  })
  const what = (text: string) => stopOf(text, 'Acme')?.what
  expect(what("this call may cost up to $1.500000, and $1.00 of this month's budget is left; it resets on 2026-11-01 (UTC)")).toBe("This model may need up to $1.50 for one message. Acme has $1 of this month's budget left.")
  expect(what('team limit: this call may cost up to $0.600000, and $0.30 is left for you; it resets on 2026-10-19 (UTC)')).toBe("This model may need up to $0.60 for one message. Your team's limit has $0.30 left.")
  expect(what("person limit: this call may cost up to $1.500000, and $0.00 of your $2.00 monthly limit is left (the organization's default per person); it resets on 2026-11-01 (UTC)")).toBe('Your $2 monthly limit is used up.')
  expect(what('product budget: this call may cost up to $0.600000, and $0.30 is left of the weekly budget of nexus chat; it resets on 2026-10-19 (UTC)')).toBe('This model may need up to $0.60 for one message. The weekly budget for nexus chat has $0.30 left.')
  expect(what("this call may cost up to $0.600000 with Nexus's rate, and $0.100000 of the Nexus credits is left: buy more in Billing (`nexus billing`), add your own key for this provider (`nexus keys add <provider> <key>`), or ask for fewer tokens")).toBe('This model may need up to $0.60 for one message. Acme has $0.10 of Nexus credits left.')
  expect(what("this call may cost up to $0.35 with Nexus's rate, and $0.20 of this month's usage limit of $50.00 is left: an owner or an admin raises the limit")).toBe('This model may need up to $0.35 for one message. Acme has $0.20 of its $50 usage limit left.')
  expect(what('this call may cost up to $0.120000, and $0.010000 of the Nexus credit is left: add your own key')).toBe('This model may need up to $0.12 for one message. Acme has $0.01 of Nexus credit left.')
  expect(what('the free start pays for cheaper models only: pick a cheaper model, or add your own key')).toBe("The free start doesn't cover this model.")
  expect(what('you hold no seat in this organization, so its plan’s allowance does not pay for your calls')).toBe("You have no seat in Acme, so its plan doesn't pay for your messages.")
  expect(what('the Nexus credits are used up and this organization does not pay after the fact: buy credits')).toBe("Acme's Nexus credits are used up.")
  expect(what('a payment on the card was disputed, so calls the card pays stopped')).toBe("A payment for Acme didn't go through.")
  expect(what('a charge for usage failed, and $3.00 of usage is unpaid, so calls the card pays stopped')).toBe("A payment for Acme didn't go through.")
  expect(what('a charge of $3.00 for usage is still going through, and until it is paid')).toBe('A payment for Acme is still going through.')
  expect(what('this organization has an unpaid Nexus invoice for 2026-11; an owner can pay it in billing')).toBe('A payment for Acme is past due.')
  // As Codex and an older Claude Code pass it on.
  expect(what('unexpected status 402 Payment Required: the Nexus credits are used up, url: https://api.nexus.inc/v1/responses')).toBe("Acme's Nexus credits are used up.")
  expect(what('API Error: 402 {"type":"error","error":{"type":"billing_error","message":"the Nexus credits are used up"}}')).toBe("Acme's Nexus credits are used up.")
  expect(what('API Error: 402 something new')).toBeUndefined()
  expect(what('API Error: 500 person limit: this call may cost up to $1.00')).toBeUndefined()
})
