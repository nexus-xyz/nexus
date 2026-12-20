import { clearProjectScope, sessionTicket } from "./project-memory-scope";
import { forgetMissingProjects, parseProjects, saveProjects, type MemoryAccount, type ProjectEntry } from "./project-memory-store";

/** What a read of the project list came to: the list, an answer that is not a whole list, or a scope that ended. */
export type ProjectsRead = { kind: "list"; projects: ProjectEntry[] } | { kind: "invalid" } | { kind: "ended" };

/**
 * Reads the organization's project list with `request` (`GET /v1/projects`). Its ticket is taken when the read starts:
 * an answer that lands after a sign-out or an organization switch keeps and shows nothing. Only a whole list is kept as
 * the account's last good list, and only it forgets the copies of projects missing from it. A failure of a read whose
 * scope still holds throws, for the view to say.
 */
export async function readProjects(request: () => Promise<unknown>, account: MemoryAccount | undefined): Promise<ProjectsRead> {
  const ticket = sessionTicket();
  let answer: unknown;
  try {
    answer = await request();
  } catch (error) {
    if (!ticket.live()) return { kind: "ended" };
    throw error;
  }
  if (!ticket.live()) return { kind: "ended" };
  const projects = parseProjects(answer);
  if (!projects) return { kind: "invalid" };
  if (account) {
    saveProjects(account, projects);
    forgetMissingProjects(
      account,
      projects.map((project) => project.id),
      clearProjectScope,
    );
  }
  return { kind: "list", projects };
}
