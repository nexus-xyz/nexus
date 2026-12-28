import { relayChangedTurns, relayChanges, relayCommit, relayDiff, relayDiffTargets, relayGitState, relayPullRequest, type CloudRelay } from "@nexus/kit/cloud-relay";
import type { Against, FileDiff, SessionGit } from "@nexus/kit/protocol/types";
import { parseUnifiedDiff, type DiffFile } from "@nexus/kit/unified-diff";
import type { CloudSteer, SteerTarget } from "./cloud-steer";
import type { SessionCalls } from "./core-session-calls";

/** What the Changes screen shows. */
export interface CloudChanges {
  /** `repos`: the repositories inside a folder that is none itself. */
  git: Pick<Awaited<ReturnType<typeof relayGitState>>, "branch" | "repos" | "upstream" | "base" | "uncommitted">;
  /** The branch it compares with when the session has no base of its own. */
  base: string | null;
  files: DiffFile[];
  truncated: boolean;
}

/** The most of a diff on the screen, in characters, as a session's machine cuts it. */
const MOST = 2 << 20;
/** What git says when a commit has nothing to take. */
const NOTHING_TO_COMMIT = "Nothing to commit.";
/** How many letters of a commit's id people read. */
const SHORT_ID = 7;

/**
 * A cloud session's changes and what the person does with them. Over the core protocol when Gateway serves the session's
 * folder there (`fullWorkspace`), else through the session's machine, which wakes when it sleeps.
 */
export function cloudChanges(steer: Pick<CloudSteer, "calls" | "runOnMachine">, target: SteerTarget) {
  const folder = async () => {
    const calls = steer.calls(target);
    return await calls?.offers("fullWorkspace") ? calls : undefined;
  };
  return {
    async read(onWake?: () => void): Promise<CloudChanges> {
      const calls = await folder();
      return (calls && await readOverCore(calls)) ?? steer.runOnMachine(target, readOverRelay, onWake);
    },
    /** Commits everything, then pushes when asked. Answers the commit's short id, when it is known. */
    async commit(message: string, push: boolean): Promise<string | undefined> {
      const calls = await folder();
      const git = calls && await commitOverCore(calls, message, push);
      if (git) return git.commits?.[0]?.id.slice(0, SHORT_ID);
      return steer.runOnMachine(target, async (relay, threadId) => {
        await relayCommit(relay, { threadId, message, push });
        // The commit returns Git state. Read HEAD for the receipt even if the diff hasn't refreshed yet.
        const targets = await relayDiffTargets(relay, { threadId }).catch(() => undefined);
        return targets?.commits[0]?.short;
      });
    },
    /** Commits what is there, pushes, and opens the pull request. Answers its address. */
    async openPull(title: string, body: string): Promise<string | undefined> {
      const calls = await folder();
      const opened = await calls?.change("openSessionPullRequest", { title, body });
      if (opened) return opened.url;
      const thread = await steer.runOnMachine(target, (relay, threadId) => relayPullRequest(relay, { threadId, title, body }));
      return thread.worktree?.pullRequest ?? undefined;
    },
  };
}

async function readOverRelay(relay: CloudRelay, threadId: string): Promise<CloudChanges> {
  const [git, turns, targets] = await Promise.all([
    relayGitState(relay, { threadId }),
    relayChangedTurns(relay, { threadId }),
    relayDiffTargets(relay, { threadId }),
  ]);
  const patch = turns.length
    ? await relayChanges(relay, { threadId, turn: null })
    : git.repos === null
      ? await relayDiff(relay, { threadId, source: { kind: "uncommitted" } })
      : { diff: "", truncated: false };
  return { git, base: targets.base, files: parseUnifiedDiff(patch.diff), truncated: patch.truncated };
}

async function readOverCore(calls: SessionCalls): Promise<CloudChanges | undefined> {
  const git = await calls.read("getSessionGit", {});
  // Only the session's owner gets the folder, and all that is in it.
  if (!git?.folder) return undefined;
  const against: Against | undefined = git.recordedTurns?.length ? { kind: "session" } : git.repository ? { kind: "head" } : undefined;
  const diffs = against ? await diffsOverCore(calls, against) : { files: [], truncated: false };
  return diffs && { git: stateOf(git), base: git.baseBranch ?? null, ...diffs };
}

const stateOf = (git: SessionGit): CloudChanges["git"] => ({
  branch: git.branch ?? null,
  repos: git.repository ? null : git.repositories ?? [],
  upstream: git.upstream ?? null,
  base: git.base ?? null,
  uncommitted: git.uncommitted ?? null,
});

async function diffsOverCore(calls: SessionCalls, against: Against): Promise<Pick<CloudChanges, "files" | "truncated"> | undefined> {
  const files: DiffFile[] = [];
  let truncated = false;
  let size = 0;
  let cursor: string | undefined;
  do {
    const page = await calls.read("listSessionDiffs", { against, cursor });
    if (!page) return undefined;
    for (const diff of page.diffs) {
      files.push(fileOf(diff));
      truncated ||= !!diff.tooLarge;
      for (const { lines } of diff.hunks) for (const line of lines) size += line.length + 1;
    }
    cursor = page.next ?? undefined;
  } while (cursor && size <= MOST);
  return { files, truncated: truncated || !!cursor };
}

/** A changed file as the screen reads it from git's own diff. */
function fileOf({ file, hunks, tooLarge }: FileDiff): DiffFile {
  const headers = [
    file.status === "added" ? "new file" : file.status === "deleted" ? "deleted file" : undefined,
    file.from ? `rename from ${file.from}` : undefined,
    file.from ? `rename to ${file.path}` : undefined,
    file.binary ? "Binary file" : undefined,
    tooLarge ? "Too large to show." : undefined,
  ].filter((header) => header !== undefined);
  // As git writes it: no count for one line.
  const range = (start: number, lines: number) => lines === 1 ? `${start}` : `${start},${lines}`;
  return {
    path: file.path, added: file.added, removed: file.removed, headers,
    hunks: hunks.map(({ oldStart, oldLines, newStart, newLines, heading, lines }) => ({
      header: `@@ -${range(oldStart, oldLines)} +${range(newStart, newLines)} @@${heading ? ` ${heading}` : ""}`,
      lines: lines.map((text) => ({ kind: text.startsWith("+") ? "add" : text.startsWith("-") ? "remove" : "context", text })),
    })),
  };
}

async function commitOverCore(calls: SessionCalls, message: string, push: boolean): Promise<SessionGit | undefined> {
  let committed: SessionGit | undefined;
  try {
    committed = await calls.change("runSessionGit", { action: { kind: "commit", message } });
    if (!committed || !push) return committed;
  } catch (error) {
    // There can be older commits to push.
    if (!push || !(error instanceof Error) || error.message !== NOTHING_TO_COMMIT) throw error;
  }
  const pushed = await calls.change("runSessionGit", { action: { kind: "push" } });
  // The machine would commit again.
  if (!pushed && committed) throw new Error("The commit is made, and the push did not start. Push again.");
  return pushed;
}
