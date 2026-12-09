import { describe, expect, it } from "vitest";
import {
  artifactHideTarget,
  artifactKeys,
  commentHideTarget,
  hiddenBy,
  hideAuthor,
  parseHidden,
  unhideAuthor,
  visibleComments,
  type HiddenAuthor,
} from "./hidden-authors";

const at = new Date("2026-12-09T10:00:00Z");
const entry = (key: string): HiddenAuthor => ({ key, label: key, hiddenAt: at.toISOString() });
const comment = (id: string, author: string | undefined, extra: { mine?: boolean; threadId?: string } = {}) => ({ id, author, mine: false, ...extra });

describe("hidden authors", () => {
  it("hides a teammate's share by its author, and an outside one by its organization", () => {
    const teammate = { id: "art_1", author: { email: "Ana@Acme.example", name: "Ana" }, organization: "Acme" };
    expect(artifactHideTarget(teammate, false, at)).toEqual({ key: "person:ana@acme.example", label: "Ana", hiddenAt: at.toISOString() });
    expect(artifactHideTarget({ id: "art_2", author: {}, organization: "Globex" }, true, at)?.key).toBe("org:globex");
    // Outside, with no organization named: only this share.
    expect(artifactHideTarget({ id: "art_3", title: "Plan", author: {} }, true, at)).toMatchObject({ key: "artifact:art_3", label: "Plan" });
  });

  it("offers nothing to hide on your own share or comment", () => {
    expect(artifactHideTarget({ id: "art_1", mine: true, author: { email: "me@acme.example" } }, false)).toBeUndefined();
    expect(commentHideTarget({ id: "pcm_1", author: "Me", mine: true })).toBeUndefined();
  });

  it("matches a share on any of its keys", () => {
    const share = { id: "art_9", pageId: "pag_9", author: { email: "bo@globex.example" }, organization: "Globex" };
    expect(artifactKeys(share)).toEqual(["artifact:art_9", "page:pag_9", "person:bo@globex.example", "org:globex"]);
    expect(hiddenBy([entry("org:globex")], artifactKeys(share))?.key).toBe("org:globex");
    expect(hiddenBy([entry("page:pag_9")], artifactKeys(share))?.key).toBe("page:pag_9");
    expect(hiddenBy([entry("org:initech")], artifactKeys(share))).toBeUndefined();
  });

  it("filters a hidden person's comments, and the replies to a hidden thread, never your own", () => {
    const comments = [
      comment("pcm_1", "Bo"),
      comment("pcm_2", "Ana", { threadId: "pcm_1" }),
      comment("pcm_3", "Ana"),
      comment("pcm_4", "Bo", { threadId: "pcm_3" }),
      comment("pcm_5", "bo", { mine: true }),
      comment("pcm_6", undefined),
    ];
    const hidden = [entry("person:bo")];
    expect(visibleComments(comments, hidden).map((c) => c.id)).toEqual(["pcm_3", "pcm_5", "pcm_6"]);
    // An author not shown hides only that comment.
    expect(commentHideTarget(comments[5]!, at)?.key).toBe("comment:pcm_6");
    expect(visibleComments(comments, [entry("comment:pcm_6")]).map((c) => c.id)).not.toContain("pcm_6");
    expect(visibleComments(comments, [])).toBe(comments);
  });

  it("adds, removes and reads the stored list", () => {
    const list = hideAuthor(hideAuthor([], entry("org:globex")), entry("org:globex"));
    expect(list).toHaveLength(1);
    expect(unhideAuthor(list, "org:globex")).toEqual([]);
    expect(parseHidden(JSON.stringify(list))).toEqual(list);
    expect(parseHidden("not json")).toEqual([]);
    expect(parseHidden(JSON.stringify([{ key: 1 }, null, entry("person:bo")]))).toEqual([entry("person:bo")]);
  });
});
