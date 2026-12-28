import type { ProposedAgent } from '@shared/nexus-kit/protocol/types'
import { lines } from './asked'

/** All of an agent that is to be the person's own. The proposal itself stands last, as it was written. */
export function askedAgent({ command, program, folder, tools, environment, args, profile, ...more }: ProposedAgent): Record<string, unknown> {
  return {
    Program: program ?? command,
    ...(command && program && command !== program && { 'Written as': command }),
    // Each apart, as the program gets them: a space in one is a space, and no new argument.
    ...(args.length ? Object.fromEntries(args.map((one, at) => [`Argument ${at + 1}`, one])) : { Arguments: 'None' }),
    'Works in': folder === 'project' ? "The project's folder" : folder,
    'Nexus tools': tools.length ? tools.join(', ') : 'None',
    'Needs these variables': environment.length ? environment.join(', ') : 'None',
    ...lines(more, { name: ['Name', more.name] }),
    'Whole proposal': pretty(profile),
  }
}
function pretty(json: string): string {
  try {
    return JSON.stringify(JSON.parse(json), null, 2)
  } catch {
    return json
  }
}
