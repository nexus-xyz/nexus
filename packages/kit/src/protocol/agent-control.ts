/**
 * The client of the agent control test (docs/protocol, Testing). It starts a session whose agent hands work to other
 * sessions, waits for the end of the work, and reads the turn of each one: what a script needs to drive agents.
 *
 * It uses nothing but the protocol. scripts/agent-control.ts runs it as a program.
 */
import { Client } from "./client";
import { type Outcome, takeOver } from "./second-client";
import type { SessionRow, StartIntent } from "./types";

export interface Delegated {
  /** The session it started. */
  lead: Outcome & { id: string; firstTurn: string };
  /** The sessions its agent started, oldest first. */
  children: (Outcome & { row: SessionRow })[];
}

/** Starts a session and follows it, and the sessions it started, to the end. It allows each prompt that opens. */
export async function delegate(client: Client, start: StartIntent, started: (session: string) => void = () => {}): Promise<Delegated> {
  const { row, turn } = await client.call("createSession", { ...start, idempotencyKey: Client.newKey() });
  started(row.id);
  const lead = await takeOver(client, row.id);
  const rows = (await everySession(client)).filter(({ parent }) => parent === row.id);
  rows.sort((a, b) => Date.parse(a.createdAt) - Date.parse(b.createdAt));
  const children = await Promise.all(rows.map(async (child) => ({ row: child, ...(await takeOver(client, child.id)) })));
  return { lead: { id: row.id, firstTurn: turn, ...lead }, children };
}

async function everySession(client: Client): Promise<SessionRow[]> {
  const rows: SessionRow[] = [];
  let cursor: string | null | undefined;
  do {
    const page = await client.call("listSessions", { cursor });
    rows.push(...page.rows);
    cursor = page.next;
  } while (cursor);
  return rows;
}
