// A refused call that money or a limit explains: what it says, and what to do. The desktop app's words.

export interface Stop {
  what: string
  why?: string
  /** The page that fixes it, and the permission it takes. Without that permission the person asks. */
  fix?: { label: string; section: 'usage' | 'usage-limits' | 'billing' | 'providers'; needs: 'budgets.manage' | 'org.billing' | 'provider_keys.manage' }
  /** The message to send someone who can fix it. */
  ask?: string
  /** A model that costs less would fit in what is left. */
  smaller?: true
  /** The models that go on. With any other one, the same message is refused again. */
  covered?: readonly { id: string; name: string }[]
  /** From this moment on the same message can pass, in Unix ms. Until then it is refused again. */
  back?: number
  /** A new session is what goes on: the same message is refused here again. */
  fresh?: true
}

const KEEPS = 'Your own keys keep working.'
const LEVELS = [
  ["The organization's budget", (org: string) => `${org}'s budget`, (org: string) => `${org}'s Nexus budget`],
  ["Your team's budget", (org: string) => `Your team's budget in ${org}`, (org: string) => `My team's Nexus budget in ${org}`],
  ['Your monthly limit', (org: string) => `Your monthly limit in ${org}`, (org: string) => `My Nexus limit in ${org}`],
] as const

/** The budget that is used up, or does not cover this call. */
export function budgetStop(org: string, usedUp = true, level = 0, resumes?: string): Stop {
  const [, subject, asked] = LEVELS[level]!
  return {
    what: `${subject(org)} ${usedUp ? 'is used up' : "doesn't cover this call"}.`,
    why: resumes && `Calls resume ${resumes}.`,
    fix: { label: 'Raise limit', section: 'usage-limits', needs: 'budgets.manage' },
    ask: `${asked(org)} is used up. Could you raise it?`,
  }
}

const billing = (org: string, what: string, label: string): Stop => ({
  what,
  why: KEEPS,
  fix: { label, section: 'billing', needs: 'org.billing' },
  ask: `Could you check ${org}'s billing in Nexus? Models that run on Nexus credits are paused.`,
})

const STARTS: [start: string, stop: (org: string) => Stop][] = [
  ["Your free start doesn't cover this call", (org) => billing(org, `${org}’s free credit doesn’t cover this call.`, 'Set up billing')],
  ["Your Nexus credits don't cover this call", (org) => billing(org, `${org}'s Nexus credits don't cover this call.`, 'Buy credits')],
  ["Pay as you go isn't set up.", (org) => billing(org, `${org} hasn't set up billing for Nexus usage.`, 'Set up billing')],
  ["A payment didn't go through", (org) => billing(org, `A payment for ${org} didn't go through.`, 'Fix payment')],
  ['A payment on the card was disputed', (org) => billing(org, `A payment for ${org} didn't go through.`, 'Fix payment')],
  ['The bank wants you to confirm a payment', (org) => billing(org, `The bank wants an owner of ${org} to confirm a payment.`, 'Confirm payment')],
  ['A payment is past due', (org) => billing(org, `A payment for ${org} is past due.`, 'Pay invoice')],
  [
    'A payment is still going through',
    (org) => ({ what: `A payment for ${org} is still going through.`, why: 'A card payment takes seconds, and a bank payment can take a few days.' }),
  ],
]

const usageLimit = (org: string, usedUp: boolean): Stop => ({
  what: `${org}'s usage limit ${usedUp ? 'is used up' : "doesn't cover this call"}.`,
  why: KEEPS,
  fix: { label: 'Raise limit', section: 'usage', needs: 'org.billing' },
  ask: `${org}'s Nexus usage limit is used up. Could you raise it?`,
})

// Gateway's own words, which an agent passes on as they are.

/** Without what an agent puts before them: `API Error: 402 …`, or `unexpected status 402 Payment Required: …, url: …`. */
function refusalOf(said: string): string {
  const passed = /^(?:API Error: 402|unexpected status 402 Payment Required:)\s+([\s\S]*)$/.exec(said.trim())?.[1]?.replace(/, url: \S+[\s\S]*$/, '')
  if (!passed?.startsWith('{')) return passed ?? said
  try {
    const { error } = JSON.parse(passed) as { error?: { message?: unknown } }
    return typeof error?.message === 'string' ? error.message : said
  } catch {
    return said
  }
}

/** Dollars to the cent: a cost rounds up and what is left rounds down, so neither reads better than it is. */
const money = (usd: string, round: (cents: number) => number) => {
  const cents = round(Math.round(Number(usd) * 1e6) / 1e4)
  return `$${cents % 100 ? (cents / 100).toFixed(2) : cents / 100}`
}
const COST = /^(?:(person|team) limit: |(product) budget: )?this call may cost up to \$([\d.]+)(?: with Nexus's rate)?, and \$([\d.]+) (.*)$/i
const reset = (text: string) => {
  const day = /resets on (\d{4}-\d\d-\d\d)/.exec(text)?.[1]
  return day && `It resets ${new Date(day).toLocaleDateString('en-US', { month: 'short', day: 'numeric', timeZone: 'UTC' })}.`
}

/** A call that may cost more than a limit, a budget or the credits still have. */
function costStop(text: string, org: string): Stop | undefined {
  const found = COST.exec(text)
  if (!found) return
  const [, level, product, cost = '', rest = '', tail = ''] = found
  const left = money(rest, Math.round)
  const needs = money(cost, Math.ceil)
  const stop = (has: string, gone: string, more: Partial<Stop>): Stop => ({
    ...(left === '$0' ? { what: gone } : { what: `This model may need up to ${needs} for one message. ${has}`, smaller: true }),
    why: reset(text),
    ...more,
  })
  const raise = (whose: string): Partial<Stop> => ({
    fix: { label: 'Raise limit', section: 'usage-limits', needs: 'budgets.manage' },
    ask: `${whose} in Nexus has ${left} left, and one message may need ${needs}. Could you raise it?`,
  })
  const pays = (label: string): Partial<Stop> => {
    const { fix, ask } = billing(org, '', label)
    return { fix, ask }
  }

  if (level?.toLowerCase() === 'person') {
    const limit = /of your \$([\d.]+) monthly limit/.exec(tail)?.[1]
    const of = limit ? `${money(limit, Math.floor)} monthly limit` : 'monthly limit'
    return stop(`You have ${left} of your ${of} left.`, `Your ${of} is used up.`, raise(`My limit in ${org}`))
  }
  if (level) return stop(`Your team's limit has ${left} left.`, "Your team's limit is used up.", raise(`My team's limit in ${org}`))
  if (product) {
    const [, every = 'monthly', name = 'this product'] = /of the (\w+) budget of (.+?); it resets/.exec(tail) ?? []
    return stop(`The ${every} budget for ${name} has ${left} left.`, `The ${every} budget for ${name} is used up.`, raise(`The ${every} budget for ${name}`))
  }
  if (tail.startsWith('of the Nexus credits')) return stop(`${org} has ${left} of Nexus credits left.`, `${org}'s Nexus credits are used up.`, pays('Buy credits'))
  if (tail.startsWith('of the Nexus credit ')) return stop(`${org} has ${left} of Nexus credit left.`, `${org}'s Nexus credit is used up.`, pays('Set up billing'))
  const usage = /^of this month's usage limit of \$([\d.]+)/.exec(tail)?.[1]
  if (usage !== undefined) {
    const of = money(usage, Math.floor)
    return stop(`${org} has ${left} of its ${of} usage limit left.`, `${org}'s ${of} usage limit is used up.`, { fix: { label: 'Raise limit', section: 'usage', needs: 'org.billing' }, ask: `${org}'s Nexus usage limit has ${left} left. Could you raise it?` })
  }
  const period = /^of (today's|this week's|this month's) budget is left/.exec(tail)?.[1]
  if (period) return stop(`${org} has ${left} of ${period} budget left.`, `${org}'s budget is used up.`, raise(`${org}'s budget`))
}

/** The rest of what Gateway refuses for money. */
function otherStop(text: string, org: string): Stop | undefined {
  if (text.startsWith('the free start pays for cheaper models only')) return { ...billing(org, "The free start doesn't cover this model.", 'Set up billing'), why: undefined, smaller: true }
  if (text.startsWith('you hold no seat in this organization')) return { what: `You have no seat in ${org}, so its plan doesn't pay for your messages.`, ask: `Could you give me a seat in ${org} in Nexus?` }
  if (text.startsWith('the Nexus credits are used up')) return billing(org, `${org}'s Nexus credits are used up.`, 'Buy credits')
  if (text.startsWith('a payment on the card was disputed') || text.startsWith('a charge for usage failed')) return billing(org, `A payment for ${org} didn't go through.`, 'Fix payment')
  if (/^a charge of \$[\d.]+ for usage is still going through/.test(text)) return { what: `A payment for ${org} is still going through.`, why: 'A card payment takes seconds, and a bank payment can take a few days.' }
  if (text.startsWith('this organization has an unpaid Nexus invoice')) return billing(org, `A payment for ${org} is past due.`, 'Pay invoice')
}

const OPEN_MODELS: Record<string, string> = { 'deepseek-v4.1-flash': 'DeepSeek V4.1 Flash', 'glm-5.3': 'GLM-5.3' }
const openModel = (id: string) => ({ id, name: OPEN_MODELS[id] ?? id })

/** What the Free plan does not cover, or not now. */
function freeStop(text: string, org: string): Stop | undefined {
  const plans: Partial<Stop> = { fix: { label: 'See plans', section: 'billing', needs: 'org.billing' }, ask: `Could you look at Nexus plans for ${org}?` }
  const day = /(?:until|back at) (\d{4}-\d\d-\d\d(?:T[\d:.]+Z)?)/.exec(text)?.[1]
  const back = day ? Date.parse(day) : undefined
  const open = /^the Free plan pays for open models: pick (.+?), or get a plan/.exec(text)?.[1]?.split(' or ').map(openModel)
  if (open) return { what: 'The Free plan covers open models.', why: `Use ${open.map(({ name }) => name).join(' or ')}.`, covered: open, ...plans }
  const slow = /pick (\S+), which goes on slower/.exec(text)?.[1]
  const goesOn: Partial<Stop> = { ...(slow && { why: `${openModel(slow).name} still works, slower.` }), covered: slow ? [openModel(slow)] : [], back }
  if (text.startsWith("this month's free amount is used")) return { what: "This month's free use is used up.", ...goesOn, ...plans }
  if (text.startsWith('full speed on the Free plan is paused for everybody')) return { what: `Free use at full speed is paused for everyone${back ? ` until ${new Date(back).toLocaleDateString('en-US', { month: 'short', day: 'numeric', timeZone: 'UTC' })}` : ''}.`, ...goesOn, ...plans }
  if (text.startsWith('the Free plan now runs one session at a time')) return { what: 'Free use now runs one session at a time, and another one is running.', why: 'Try again when it finishes.' }
  if (text.startsWith("today's free amount is used")) return { what: "Today's free use is used up.", why: 'Continue tomorrow.', back, ...plans }
  if (text.startsWith("this conversation is too long for what is left of today's free amount")) return { what: "This conversation is too long for what's left of today's free use.", why: 'Start a new one, or continue tomorrow.', fresh: true, back }
}

const isModel = (model: string | null | undefined, id: string) => model?.split('/').at(-1) === id
/** The covered models among `models`, as the session's agent names them. */
export const coveredOf = (stop: Stop, models: readonly string[]) => (stop.covered ?? []).flatMap(({ id, name }) => models.filter((one) => isModel(one, id)).slice(0, 1).map((value) => ({ value, name })))
/** Whether the same message can pass now, with `model`. */
export const canPass = ({ covered, back, fresh }: Stop, model: string | null | undefined, now: number) => (!covered && !back && !fresh) || !!covered?.some(({ id }) => isModel(model, id)) || (!!back && back <= now)

/** What a failed turn's words say about money, limits or a missing key. Undefined: it failed for another reason. */
export function stopOf(refusal: string, name: string): Stop | undefined {
  const org = name.trim() || 'Your organization'
  const said = refusalOf(refusal)
  if (said !== refusal) return stopOf(said, name)
  const known = costStop(refusal, org) ?? freeStop(refusal, org) ?? otherStop(refusal, org)
  if (known) return known
  const level = LEVELS.findIndex(([start]) => refusal.startsWith(start))
  if (level >= 0) return budgetStop(org, refusal.startsWith(`${LEVELS[level]![0]} is used up.`), level, / Calls resume (.+?)\.?$/.exec(refusal)?.[1])
  if (refusal.startsWith("Nothing is left of this month's usage limit")) return usageLimit(org, true)
  if (refusal.startsWith("This month's usage limit doesn't cover")) return usageLimit(org, false)
  const provider = /^No ([^.]+) key for this organization yet\./.exec(refusal)?.[1]
  if (provider)
    return {
      what: `${org} has no ${provider} key yet.`,
      fix: { label: 'Add key', section: 'providers', needs: 'provider_keys.manage' },
      ask: `Could you add ${/^[aeio]/i.test(provider) ? 'an' : 'a'} ${provider} key for ${org} in Nexus? \`nexus keys add ${provider.toLowerCase()}\``,
    }
  return STARTS.find(([start]) => refusal.startsWith(start))?.[1](org)
}
