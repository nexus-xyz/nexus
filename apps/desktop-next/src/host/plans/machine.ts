import WebSocket from 'ws'
import { type Gateway, GatewayError } from '@shared/gateway'
import { obj, seg, str } from '@shared/rest/read'
import { v1Call } from '../local'
import type { PlanToken } from '@shared/planToken'

// A Claude plan's token goes from this computer to the person's own cloud machine, on a server from before
// plan logins (./README.md). On any other it goes sealed: src/shared/planMachine.ts. It is the setup call that the installed Nexus app makes (`host_provision`, nexus-workbench's
// provision.rs), through Gateway's relay, which joins the two ends and keeps nothing of what goes by.

// The setup removes what it does not name. So these two are the installed app's, word for word (nexus-cloud's
// desktop/mod.rs, `playwright_config` and `AGENT_INSTRUCTIONS`).
const BROWSER = JSON.stringify({ mcpServers: { browser: { command: 'npx', args: ['-y', '@playwright/mcp@0.0.84', '--headless', '--browser', 'chrome', '--isolated', '--output-dir', '.nexus/artifacts', '--caps', 'devtools'] } } })
const INSTRUCTIONS = `# You are on a Nexus cloud machine

- This is a Linux VM in the cloud, not the person's laptop. The laptop may be closed: finish the work and report it.
- You have a browser tool (Playwright MCP, server \`browser\`). Use it to check UI work, and take screenshots of the
  result: they show in your reply.
- Start dev servers on 0.0.0.0 or 127.0.0.1 with a fixed port, and say the port. The person opens it with Preview in
  the Nexus app.
- When the work is done, push the branch and open a pull request with \`gh pr create\`. \`gh\` and git are signed in as
  the person.
- Keep secrets out of commits, logs and replies: tokens, keys, \`.env\` files, and anything in \`~/.nexus\`.
`

/** A connection to the engine of the person's own cloud machine, through Gateway's relay. Gateway checks who it is. */
export function machineSocket({ base, token, client }: { base: string; token: string | null; client: string }, machine: string): WebSocket {
  // It follows no redirect, so what goes over it goes to this address and no other.
  const socket = new WebSocket(`${base.replace(/^http/, 'ws').replace(/\/+$/, '')}/v1/cloud/machines/${seg(machine)}/connect`, {
    headers: { authorization: `Bearer ${token}`, 'x-nexus-client': client },
    handshakeTimeout: 20_000,
    perMessageDeflate: false,
  })
  // Gateway refused the connection: the error says its status and code (`host_offline` while the machine comes up), not
  // only "Unexpected server response".
  socket.once('unexpected-response', (request, response) => {
    let text = ''
    response.setEncoding('utf8')
    response.on('data', (chunk: string) => void (text.length < 4096 && (text += chunk)))
    response.on('end', () => {
      request.destroy()
      const status = response.statusCode ?? 0
      socket.emit('error', new GatewayError(`Gateway refused the machine's connection (${status})`, status, codeOf(text), null))
    })
  })
  return socket
}

/** The `error.code` of a Gateway error body. */
function codeOf(text: string): string | null {
  try {
    return str(obj(obj(JSON.parse(text)).error).code) || null
  } catch {
    return null
  }
}

/** Writes the token on the machine, in a file that only its agents' service reads. False: the machine did not keep it. */
export async function giveClaude(gateway: Gateway, machine: string, token: PlanToken): Promise<boolean> {
  const safe = gateway.forSecret()
  if (!safe) throw new Error("The connection to this Nexus server isn't encrypted, so your plan can't be connected.")
  const socket = machineSocket(safe, machine)
  // Gateway knows the person already, so the machine asks for no token of its own.
  const report = (await v1Call(socket, '', 'host_provision', { github: null, agentEnv: `CLAUDE_CODE_OAUTH_TOKEN=${token.reveal()}\n`, mcp: BROWSER, instructions: INSTRUCTIONS, gitCredential: true })) as { agentEnv?: unknown } | null
  return report?.agentEnv === 'written'
}
