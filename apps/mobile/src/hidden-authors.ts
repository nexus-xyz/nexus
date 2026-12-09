import type { ArtifactAuthor, PageComment } from "@nexus/kit";

/**
 * Authors a person hid (App Review 1.2 and 4.7.1): their shared chats, pages and comments stop showing on this phone.
 * Each entry has one key: `person:<email or name>` when the app knows the author, else `org:<name>` for an
 * organization outside the reader's, else the content's own id (`artifact:`, `page:`, `comment:`). Content matches
 * when any of its keys is hidden. `use-hidden-authors.ts` keeps the list on the device.
 */
export type HiddenAuthor = { key: string; label: string; hiddenAt: string };

type ArtifactLike = {
  id: string;
  title?: string;
  mine?: boolean;
  author?: ArtifactAuthor;
  organization?: string;
  pageId?: string;
};

const lower = (value: string) => value.trim().toLowerCase();

/** Every key a shared chat or page matches on. */
export function artifactKeys(a: ArtifactLike): string[] {
  const who = a.author?.email || a.author?.name;
  return [
    `artifact:${a.id}`,
    a.pageId ? `page:${a.pageId}` : "",
    who ? `person:${lower(who)}` : "",
    a.organization ? `org:${lower(a.organization)}` : "",
  ].filter(Boolean);
}

/**
 * What "Hide content from this author" hides for a shared chat or page: nothing of your own. From outside your
 * organization the author is not shown, so it hides the sharing organization, or this one share when that is unknown.
 */
export function artifactHideTarget(a: ArtifactLike, external: boolean, now = new Date()): HiddenAuthor | undefined {
  if (a.mine) return undefined;
  const hiddenAt = now.toISOString();
  const who = a.author?.email || a.author?.name;
  if (!external && who) return { key: `person:${lower(who)}`, label: a.author?.name || who, hiddenAt };
  if (a.organization) return { key: `org:${lower(a.organization)}`, label: a.organization, hiddenAt };
  return { key: `artifact:${a.id}`, label: a.title || "This share", hiddenAt };
}

/** Every key a comment matches on. */
export function commentKeys(c: Pick<PageComment, "id" | "author">): string[] {
  return [`comment:${c.id}`, c.author ? `person:${lower(c.author)}` : ""].filter(Boolean);
}

/** What "Hide comments from this person" hides: nothing of your own; this one comment when its author is not shown. */
export function commentHideTarget(c: Pick<PageComment, "id" | "author" | "mine">, now = new Date()): HiddenAuthor | undefined {
  if (c.mine) return undefined;
  const hiddenAt = now.toISOString();
  return c.author ? { key: `person:${lower(c.author)}`, label: c.author, hiddenAt } : { key: `comment:${c.id}`, label: "This comment", hiddenAt };
}

/** The entry that hides content with these keys, if any. */
export function hiddenBy(list: readonly HiddenAuthor[], keys: readonly string[]): HiddenAuthor | undefined {
  return list.find((entry) => keys.includes(entry.key));
}

/** The comments still shown: your own always; a reply goes with its thread's first comment. */
export function visibleComments<C extends Pick<PageComment, "id" | "author" | "mine" | "threadId">>(comments: C[], list: readonly HiddenAuthor[]): C[] {
  if (!list.length) return comments;
  const gone = new Set(comments.filter((c) => !c.mine && hiddenBy(list, commentKeys(c))).map((c) => c.id));
  return comments.filter((c) => !gone.has(c.id) && !(c.threadId && gone.has(c.threadId)));
}

export function hideAuthor(list: readonly HiddenAuthor[], entry: HiddenAuthor): HiddenAuthor[] {
  return [...list.filter((e) => e.key !== entry.key), entry];
}

export function unhideAuthor(list: readonly HiddenAuthor[], key: string): HiddenAuthor[] {
  return list.filter((e) => e.key !== key);
}

/** A stored list, read defensively: anything malformed is dropped. */
export function parseHidden(raw: string | null | undefined): HiddenAuthor[] {
  if (!raw) return [];
  try {
    const value: unknown = JSON.parse(raw);
    return Array.isArray(value)
      ? value.filter((e): e is HiddenAuthor => !!e && typeof e === "object" && typeof (e as HiddenAuthor).key === "string" && typeof (e as HiddenAuthor).label === "string")
      : [];
  } catch {
    return [];
  }
}
