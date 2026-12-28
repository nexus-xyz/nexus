// The fake engine's folder for one session: files, links and a small git, as the Rust fake's
// (crates/nexus-protocol-fake/src/workspace.rs). Its git has no remote. It compares every `against` with the last commit,
// except a commit with the one before it. A diff is one hunk from the first changed line to the last.
import { sha256 } from "@noble/hashes/sha2.js";
import type { Json, JsonObject, SetupWorkspace } from "./conformance";
import { Refusal } from "./fake-refusal";

/** Links followed for one path, before the path counts as a loop. */
const LINKS = 40;
/** The unchanged lines around a hunk. */
const AROUND = 3;

interface File {
  /** Absent: deleted. */
  now?: Uint8Array;
  /** What the last commit holds. Absent: git does not track it. */
  was?: Uint8Array;
  ignored: boolean;
}

interface Change {
  file: JsonObject & { added: number; removed: number };
  hunks: (JsonObject & { lines: string[] })[];
}

/** A repository's branches and commits, the newest first. Its files are the folder's. */
interface Repo {
  branch: string;
  branches: string[];
  commits: { view: JsonObject; changed: Change[] }[];
  /** In a worktree of the session's own: the branch it was made from, and how many of the commits that one has. */
  own?: { base: string; has: number };
}

/** Which changes an app asks for: the `against` and `repo` of its call. */
export interface Ask {
  against: JsonObject;
  repo?: string | undefined;
}

export const repoOf = ({ repo }: JsonObject): string | undefined => (typeof repo === "string" ? repo : undefined);

export const askOf = (args: JsonObject): Ask => ({ against: args.against as JsonObject, repo: repoOf(args) });

const bytesOf = (text: string) => new TextEncoder().encode(text);

export function encode(bytes: Uint8Array): string {
  return btoa(Array.from(bytes, (byte) => String.fromCharCode(byte)).join(""));
}

export function decode(data: string, param: string): Uint8Array {
  try {
    return Uint8Array.from(atob(data), (char) => char.charCodeAt(0));
  } catch {
    throw new Refusal("invalid_request", `${param} is not base64.`, param);
  }
}

/** The text of bytes that are UTF-8, or undefined. */
function textOf(bytes: Uint8Array): string | undefined {
  try {
    return new TextDecoder("utf-8", { fatal: true, ignoreBOM: true }).decode(bytes);
  } catch {
    return undefined;
  }
}

/** The bytes at the end that start a character and do not finish it. */
function unfinished(bytes: Uint8Array): number {
  for (let count = 1; count <= Math.min(3, bytes.length); count += 1) {
    const byte = bytes[bytes.length - count] ?? 0;
    if (byte >= 0x80 && byte < 0xc0) continue;
    const length = byte > 0xf4 || byte < 0xc2 ? 1 : byte >= 0xf0 ? 4 : byte >= 0xe0 ? 3 : 2;
    return length > count ? count : 0;
  }
  return 0;
}

export class FakeWorkspace {
  /** By folder: the empty path is the session's own. */
  private readonly repos: Map<string, Repo>;
  private readonly outside: Map<string, string>;
  private readonly files = new Map<string, File>();
  private readonly links: Map<string, string>;

  constructor(setup: SetupWorkspace, at: string) {
    this.links = new Map(Object.entries(setup.links ?? {}));
    this.outside = new Map(Object.entries(setup.outside ?? {}));
    for (const [path, { text, base64, was, git = "tracked" }] of Object.entries(setup.files ?? {})) {
      const now = base64 !== undefined ? decode(base64, "base64") : text !== undefined ? bytesOf(text) : undefined;
      const before = was !== undefined ? bytesOf(was) : now;
      this.files.set(path, { now, was: git === "tracked" ? before : undefined, ignored: git === "ignored" });
    }
    const folders = [...((setup.repository ?? true) ? [""] : []), ...(setup.repositories ?? [])];
    this.repos = new Map(folders.map((folder) => [folder, this.started(folder, at)]));
  }

  /** A repository with one commit. */
  private started(folder: string, at: string): Repo {
    const changed = this.byPath().flatMap(([path, { was }]) => {
      const change = within(path, folder) === undefined ? undefined : compare(path, { now: was, ignored: false });
      return change ? [change] : [];
    });
    return { branch: "main", branches: ["main"], commits: [{ view: commit(1, "Start", at), changed }] };
  }

  private get repository(): boolean {
    return this.repos.has("");
  }

  /** The repository that a call names, with its folder. Undefined: there is none. */
  private repo(name: string | undefined, guest: boolean): [string, Repo] | undefined {
    if (name !== undefined && guest) throw new Refusal("path_private", `Only the session's owner reads ${name}.`, "repo");
    const repo = this.repos.get(name ?? "");
    if (repo && name !== "") return [name ?? "", repo];
    if (name === undefined) return undefined;
    throw new Refusal("invalid_request", `${name} is not a repository in the session's folder.`, "repo");
  }

  /** The path a request means, with its links followed. A path that leaves the folder at any point is refused. */
  private resolve(path: string): string {
    const outside = () => new Refusal("path_outside_session", `${path} is outside the session's folder.`, "path");
    if (path.startsWith("/")) throw outside();
    const at: string[] = [];
    let rest = parts(path);
    let links = 0;
    for (let part = rest.shift(); part !== undefined; part = rest.shift()) {
      if (part === "..") {
        if (at.pop() === undefined) throw outside();
        continue;
      }
      at.push(part);
      const target = this.links.get(at.join("/"));
      if (target === undefined) continue;
      links += 1;
      if (links > LINKS || target.startsWith("/")) throw outside();
      at.pop();
      rest = [...parts(target), ...rest];
    }
    return at.join("/");
  }

  /** Whether the caller may read the file at a resolved path. A guest gets tracked files, and untracked files that git
   * does not ignore. */
  private readable(path: string, guest: boolean): boolean {
    return !guest || (this.repository && !inGit(path) && !this.files.get(path)?.ignored);
  }

  /** The files that exist now and that the caller may read, by path. */
  private visible(guest: boolean): [string, Uint8Array, File][] {
    return this.byPath().flatMap(([path, file]): [string, Uint8Array, File][] =>
      file.now && this.readable(path, guest) ? [[path, file.now, file]] : [],
    );
  }

  private byPath(): [string, File][] {
    return [...this.files].sort(([a], [b]) => (a < b ? -1 : 1));
  }

  private isFolder(path: string): boolean {
    const inside = (other: string) => within(other, path) !== undefined;
    return path === "" || [...this.links.keys()].some(inside) || [...this.files].some(([other, file]) => file.now && inside(other));
  }

  list(path: string, guest: boolean): JsonObject[] {
    const folder = this.resolve(path);
    // With no repository a guest learns nothing, not even which folders exist.
    if (guest && !this.repository) return [];
    if (this.files.get(folder)?.now) throw new Refusal("invalid_request", `${path} is a file.`, "path");
    if (!this.isFolder(folder)) throw missing(path);
    const entries = new Map<string, JsonObject>();
    for (const [file, bytes, { ignored }] of this.visible(guest)) {
      const rest = within(file, folder);
      if (rest === undefined) continue;
      const [name = "", ...inside] = rest.split("/");
      const seen = entries.get(name);
      if (seen) {
        // A folder counts as ignored when everything in it is.
        if (!ignored) delete seen.ignored;
        continue;
      }
      const entry: JsonObject = { name, path: join(folder, name), kind: inside.length > 0 ? "folder" : "file" };
      if (inside.length === 0) entry.size = bytes.length;
      if (ignored) entry.ignored = true;
      entries.set(name, entry);
    }
    for (const link of this.links.keys()) {
      const name = within(link, folder);
      if (name !== undefined && !name.includes("/")) entries.set(name, { name, path: link, kind: "link" });
    }
    return [...entries].sort(([a], [b]) => (a < b ? -1 : 1)).map(([, entry]) => entry);
  }

  /** Every file below a folder. A folder with ignored files alone is one entry. */
  listAll(path: string, guest: boolean): JsonObject[] {
    const folder = this.resolve(path);
    if (this.files.get(folder)?.now) throw new Refusal("invalid_request", `${path} is a file.`, "path");
    if (!this.isFolder(folder)) throw missing(path);
    const files = this.visible(guest);
    const allIgnored = (dir: string) =>
      files.every(([file, , { ignored }]) => ignored || within(file, dir) === undefined);
    const entries = new Map<string, JsonObject>();
    for (const [file, , { ignored }] of files) {
      const rest = within(file, folder);
      if (rest === undefined) continue;
      const folders = rest.split("/").slice(0, -1);
      const above = folders.map((_, index) => join(folder, folders.slice(0, index + 1).join("/")));
      const whole = ignored ? above.find(allIgnored) : undefined;
      const at = whole ?? file;
      const name = at.split("/").at(-1) ?? "";
      entries.set(at, { name, path: at, kind: whole ? "folder" : "file", ...(ignored && { ignored }) });
    }
    return [...entries.values()];
  }

  search(query: string, by: string, path: string, caseSensitive: boolean, guest: boolean): JsonObject[] {
    const folder = this.resolve(path);
    const folded = (text: string) => (caseSensitive ? text : text.toLowerCase());
    const wanted = folded(query);
    return this.visible(guest).flatMap(([file, bytes, { ignored }]): JsonObject[] => {
      if (within(file, folder) === undefined) return [];
      const mark: JsonObject = ignored ? { ignored } : {};
      if (by === "name") return folded(file).includes(wanted) ? [{ path: file, ...mark }] : [];
      return lines(textOf(bytes) ?? "").flatMap((line, index) => {
        const text = line.replace(/\r?\n$/, "");
        const start = folded(text).indexOf(wanted);
        if (start < 0) return [];
        const found = { start, length: wanted.length };
        return [{ path: file, line: index + 1, text, column: start + 1, mark: found, ...mark }];
      });
    });
  }

  read(path: string, offset: number, length: number, guest: boolean): JsonObject {
    const file = this.resolve(path);
    if (!this.readable(file, guest)) throw hidden(path);
    const bytes = this.files.get(file)?.now;
    if (!bytes) {
      if (this.isFolder(file)) throw new Refusal("invalid_request", `${path} is a folder.`, "path");
      throw missing(path);
    }
    return ranged(bytes, file, offset, length);
  }

  /** Reads a file that an answer names, also one outside the folder. */
  readOutput(path: string, offset: number, length: number): JsonObject {
    const text = this.outside.get(path);
    if (text !== undefined) return ranged(bytesOf(text), path, offset, length);
    if (path.startsWith("../")) throw missing(path);
    return this.read(path, offset, length, false);
  }

  /** Writes a file when it still has the hash the app read. Answers the new hash. */
  write(path: string, bytes: Uint8Array, base: Json | undefined, most: number): string {
    const name = this.resolve(path);
    if (inGit(name)) throw new Refusal("path_protected", `${path} is inside .git.`, "path");
    const file = this.files.get(name) ?? { ignored: false };
    if (!file.now && this.isFolder(name)) throw new Refusal("invalid_request", `${path} is a folder.`, "path");
    if (bytes.length > most) throw new Refusal("file_too_large", `A write holds at most ${most} bytes.`, "content");
    if ((file.now ? hash(file.now) : null) !== base) throw new Refusal("file_changed", `${path} changed since.`, "baseSha256");
    this.files.set(name, { ...file, now: bytes });
    return hash(bytes);
  }

  /** Deletes a file when it still has the hash the app read. */
  delete(path: string, base: Json | undefined): void {
    const cut = path.lastIndexOf("/");
    const folder = this.resolve(path.slice(0, Math.max(cut, 0)));
    const notAFile = () => new Refusal("invalid_request", `${path} is not a file.`, "path");
    if (this.links.has(join(folder, path.slice(cut + 1)))) throw notAFile();
    const name = this.resolve(path);
    if (inGit(name)) throw new Refusal("path_protected", `${path} is inside .git.`, "path");
    const file = this.files.get(name);
    if (!file?.now) throw this.isFolder(name) ? notAFile() : missing(path);
    if (hash(file.now) !== base) throw new Refusal("file_changed", `${path} changed since.`, "baseSha256");
    this.files.set(name, { ...file, now: undefined });
  }

  /** What an agent's tool does: it writes or deletes a file with no check. */
  agentWrites(path: string, text?: string): void {
    const file = this.files.get(path) ?? { ignored: false };
    this.files.set(path, { ...file, now: text === undefined ? undefined : bytesOf(text) });
  }

  /** The changes the caller may read, by path. */
  private compared({ against, repo }: Ask, guest: boolean): Change[] {
    const found = this.repo(repo, guest);
    if (!found) return [];
    const [folder, { commits }] = found;
    const mine = (path: string) => within(path, folder) !== undefined && this.readable(path, guest);
    if (against.kind === "commit") {
      const commit = commits.find(({ view }) => view.id === against.id);
      if (!commit) throw new Refusal("invalid_request", `There is no commit ${String(against.id)} here.`, "against");
      return commit.changed.filter(({ file }) => mine(String(file.path)));
    }
    return this.byPath().flatMap(([path, file]) => {
      const change = file.ignored || inGit(path) || !mine(path) ? undefined : compare(path, file);
      return change ? [change] : [];
    });
  }

  /** The changed files the caller may read, by path. */
  changes(ask: Ask, guest: boolean): Change["file"][] {
    return this.compared(ask, guest).map(({ file }) => file);
  }

  diff(path: string, ask: Ask, guest: boolean, most: number): JsonObject {
    const name = this.resolve(path);
    if (!this.readable(name, guest)) throw hidden(path);
    const change = this.compared(ask, guest).find(({ file }) => file.path === name);
    if (!change) {
      if (!this.files.has(name)) throw missing(path);
      return { file: null, hunks: [] };
    }
    if (sizeOf(change) > most) {
      const { added, removed } = change.file;
      throw new Refusal("diff_too_large", `A diff holds at most ${most} bytes.`, undefined, { added, removed });
    }
    return { file: change.file, hunks: change.hunks };
  }

  /** The changed files with their hunks, each page of at most `files` files and about `bytes` bytes. */
  diffs(args: JsonObject, guest: boolean, most: { files: number; bytes: number }): JsonObject {
    const { items, next } = page(this.compared(askOf(args), guest), args, most.files);
    const diffs: JsonObject[] = [];
    let bytes = 0;
    for (const change of items) {
      const size = sizeOf(change);
      const tooLarge = size > most.bytes;
      bytes += tooLarge ? 0 : size;
      if (bytes > most.bytes) return { diffs, next: String(Number(args.cursor ?? 0) + diffs.length) };
      diffs.push({ file: change.file, hunks: tooLarge ? [] : change.hunks, ...(tooLarge && { tooLarge }) });
    }
    return { diffs, ...next };
  }

  git(repo: string | undefined, guest: boolean): JsonObject {
    const found = this.repo(repo, guest);
    if (!found) {
      const none = { repository: false, branches: [], commits: [], pullRequests: [] };
      if (guest || this.repos.size === 0) return none;
      const repositories = [...this.repos].map(([path, { branch }]) => {
        const files = this.changes({ against: HEAD, repo: path }, false);
        return { clean: files.length === 0, view: { path, branch, uncommitted: total(files) } };
      });
      repositories.sort((a, b) => Number(a.clean) - Number(b.clean));
      return { ...none, repositories: repositories.map(({ view }) => view) };
    }
    const [, { branch, branches, commits, own }] = found;
    return {
      repository: true,
      branch,
      branches: own ? [] : branches,
      ...(branch !== "main" && { baseBranch: "main" }),
      ...(own && { base: { name: own.base, ahead: commits.length - own.has, behind: 0 } }),
      uncommitted: total(this.changes({ against: HEAD, repo }, false)),
      commits: commits.map(({ view }) => view),
      pullRequests: [],
      // The fake's git has no remote.
      ...(!guest && { remotes: [] }),
    };
  }

  get ownBranch(): Repo["own"] {
    return this.repos.get("")?.own;
  }

  /** The session's folder is a worktree from now on, on a branch of its own. */
  moveToOwnBranch(branch: string): void {
    const repo = this.repos.get("");
    if (!repo) {
      throw new Refusal("invalid_request", "Only a project at the top of a git repository can move a session into a worktree.");
    }
    repo.own = { base: repo.branch, has: repo.commits.length };
    switchTo(repo, branch);
  }

  /**
   * `finishSession` `merge` for a session with a branch of its own. The branch it was made from never changes in the
   * fake, so nothing conflicts.
   */
  mergeBack(): JsonObject {
    const repo = this.repos.get("");
    if (!repo?.own) {
      throw new Refusal("invalid_request", "This session has no branch of its own to merge: it works in its project's folder.");
    }
    const left = this.compared({ against: HEAD }, false).length;
    if (left > 0) throw new Refusal("invalid_request", `The session left work it did not commit in ${left} files.`);
    const { branch, commits, own } = repo;
    if (own.has === commits.length) return { kind: "upToDate", branch, into: own.base };
    own.has = commits.length;
    return { kind: "merged", branch, into: own.base, commit: commits[0]?.view.id ?? null };
  }

  runGit(action: JsonObject, name: string | undefined, at: string): void {
    const failed = (output: string) => new Refusal("git_failed", "Git refused the action.", undefined, { output });
    const found = this.repo(name, false);
    if (action.kind === "init") {
      if (found) throw failed("The folder is in a git repository already.");
      // As `git init` makes one.
      this.repos.set("", { branch: "main", branches: [], commits: [] });
      return;
    }
    if (!found) throw failed("fatal: not a git repository (or any of the parent directories): .git");
    const [folder, repo] = found;
    const branch = String(action.name);
    switch (action.kind) {
      case "commit": {
        const all = this.compared({ against: HEAD, repo: name }, false);
        if (all.length === 0) throw failed("nothing to commit, working tree clean");
        const files = action.files as string[] | undefined;
        const same = files?.find((path) => !all.some(({ file }) => file.path === path));
        if (same !== undefined) throw failed(`No change to commit in ${same}.`);
        if (files?.length === 0) throw failed("Pick at least one file to commit.");
        const changed = all.filter(({ file }) => files?.includes(String(file.path)) ?? true);
        for (const [path, file] of [...this.files]) {
          const inside = within(path, folder);
          if (inside === undefined || !(files?.includes(inside) ?? true)) continue;
          if (!file.now) this.files.delete(path);
          else if (!file.ignored) this.files.set(path, { ...file, was: file.now });
        }
        const subject = String(action.message).split("\n")[0] ?? "";
        repo.commits.unshift({ view: commit(repo.commits.length + 1, subject, at), changed });
        break;
      }
      case "fetch":
        break;
      case "pull":
        throw failed("There is no tracking information for the current branch.");
      case "push":
        throw failed("fatal: 'origin' does not appear to be a git repository");
      case "createBranch":
        if (repo.branches.includes(branch)) throw failed(`fatal: a branch named '${branch}' already exists`);
        switchTo(repo, branch);
        break;
      case "switchBranch":
        if (!repo.branches.includes(branch)) throw failed(`fatal: invalid reference: ${branch}`);
        switchTo(repo, branch);
        break;
      default:
        throw new Refusal("invalid_request", `Unknown git action ${String(action.kind)}.`, "action");
    }
  }
}

function switchTo(repo: Repo, name: string): void {
  repo.branches = [name, ...repo.branches.filter((branch) => branch !== name)];
  repo.branch = name;
}

const HEAD: JsonObject = { kind: "head" };

/** What a file is by its name. The fake knows a few. */
const MEDIA_TYPES: Record<string, string> = {
  md: "text/markdown",
  png: "image/png",
  mp4: "video/mp4",
  pdf: "application/pdf",
  docx: "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
};

function mediaType(path: string): { mediaType?: string } {
  const type = MEDIA_TYPES[/\.([^./]+)$/.exec(path)?.[1] ?? ""];
  return type === undefined ? {} : { mediaType: type };
}

const sizeOf = ({ hunks }: Change) =>
  hunks.flatMap((hunk) => hunk.lines).reduce((sum, line) => sum + bytesOf(line).length, 0);

/** At most `length` bytes of a file from byte `offset`. */
function ranged(bytes: Uint8Array, path: string, offset: number, length: number): JsonObject {
  const start = Math.min(offset, bytes.length);
  const range = bytes.slice(start, start + length);
  // A character that the range cuts goes to the next range.
  const cut = textOf(range) === undefined ? unfinished(range) : 0;
  const whole = range.slice(0, range.length - cut);
  const text = whole.length > 0 || range.length === 0 ? textOf(whole) : undefined;
  const next = start + (text === undefined ? range.length : whole.length);
  return {
    content: text ?? encode(range),
    encoding: text === undefined ? "base64" : "utf8",
    size: bytes.length,
    sha256: hash(bytes),
    nextOffset: next < bytes.length ? next : null,
    ...mediaType(path),
  };
}

export function total(files: Change["file"][]): JsonObject {
  const sum = (field: "added" | "removed") => files.reduce((count, file) => count + file[field], 0);
  return { files: files.length, added: sum("added"), removed: sum("removed") };
}

/** One page of a list, and the cursor of the next. The cursor is the next item's place, as text. */
export function page<T>(items: T[], { cursor, limit }: JsonObject, most: number): { items: T[]; next: { next?: string } } {
  if (typeof cursor === "string" && !/^\d+$/.test(cursor)) {
    throw new Refusal("invalid_request", "cursor is not from an earlier page.", "cursor");
  }
  const from = Number(cursor ?? 0);
  const next = from + Math.min(Math.max(Number(limit ?? most), 1), most);
  return { items: items.slice(from, next), next: next < items.length ? { next: String(next) } : {} };
}

const commit = (number: number, subject: string, at: string): JsonObject => ({
  id: number.toString(16).padStart(7, "0"),
  subject,
  author: "Nexus",
  at,
});

const parts = (path: string) => path.split("/").filter((part) => part !== "" && part !== ".");

const join = (folder: string, name: string) => (folder === "" ? name : `${folder}/${name}`);

/** The rest of `path` below `folder`, when it is inside. */
function within(path: string, folder: string): string | undefined {
  if (folder === "") return path;
  return path.startsWith(`${folder}/`) ? path.slice(folder.length + 1) : undefined;
}

/** Inside a `.git` folder, at any depth. In any letter case: some file systems do not tell them apart. */
const inGit = (path: string) => path.split("/").some((part) => part.toLowerCase() === ".git");

const hash = (bytes: Uint8Array) => Array.from(sha256(bytes), (byte) => byte.toString(16).padStart(2, "0")).join("");

const missing = (path: string) => new Refusal("file_not_found", `No ${path} in the session's folder.`, "path");

const hidden = (path: string) => new Refusal("path_private", `Only the session's owner reads ${path}.`, "path");

const lines = (text: string) => text.match(/[^\n]*\n|[^\n]+$/g) ?? [];

/** A file's changes since the last commit. Undefined when nothing changed. */
function compare(path: string, { now, was }: File): Change | undefined {
  if (now === was || (now && was && hash(now) === hash(was))) return undefined;
  const status = !was ? "added" : !now ? "deleted" : "modified";
  const [before, after] = [textOf(was ?? new Uint8Array()), textOf(now ?? new Uint8Array())];
  if (before === undefined || after === undefined) {
    return { file: { path, status, added: 0, removed: 0, binary: true }, hunks: [] };
  }
  const { hunk, added, removed } = hunkOf(lines(before), lines(after));
  return { file: { path, status, added, removed }, hunks: hunk ? [hunk] : [] };
}

function hunkOf(old: string[], now: string[]): { hunk?: Change["hunks"][number]; added: number; removed: number } {
  let before = 0;
  while (before < Math.min(old.length, now.length) && old[before] === now[before]) before += 1;
  let after = 0;
  while (after < Math.min(old.length, now.length) - before && old.at(-1 - after) === now.at(-1 - after)) after += 1;
  const removed = old.slice(before, old.length - after);
  const added = now.slice(before, now.length - after);
  if (removed.length === 0 && added.length === 0) return { added: 0, removed: 0 };
  const first = Math.max(before - AROUND, 0);
  const tail = Math.min(after, AROUND);
  const write = (sign: string, from: string[]) =>
    from.flatMap((line) =>
      line.endsWith("\n") ? [sign + line.slice(0, -1)] : [sign + line, "\\ No newline at end of file"],
    );
  const kept = before - first + tail;
  const [oldLines, newLines] = [kept + removed.length, kept + added.length];
  // Git names the line before an empty side.
  const start = (count: number) => (count === 0 ? first : first + 1);
  const hunk = {
    oldStart: start(oldLines),
    oldLines,
    newStart: start(newLines),
    newLines,
    lines: [
      ...write(" ", old.slice(first, before)),
      ...write("-", removed),
      ...write("+", added),
      ...write(" ", old.slice(old.length - after, old.length - after + tail)),
    ],
  };
  return { hunk, added: added.length, removed: removed.length };
}
