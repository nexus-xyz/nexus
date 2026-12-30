// @vitest-environment happy-dom
import type { PageComment, PageComments } from "@nexus/kit";
import { act, createElement, type ComponentProps, type ReactNode } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const sent = vi.hoisted(() => [] as unknown[]);
const createPageComment = vi.hoisted(() => vi.fn(async () => ({})));
const resolvePageComment = vi.hoisted(() => vi.fn(async () => ({})));
const pageComments = vi.hoisted(() => vi.fn());
const hidden = vi.hoisted(() => ({ list: [] as { key: string; label: string; hiddenAt: string; report?: string; unsent?: unknown; aliases?: string[] }[] }));

type Props = { children?: ReactNode; onPress?: () => void; accessibilityLabel?: string; testID?: string; disabled?: boolean };
vi.mock("react-native", () => ({
  View: ({ children }: Props) => createElement("div", null, children),
  Text: ({ children }: Props) => createElement("span", null, children),
  ScrollView: ({ children }: Props) => createElement("div", null, children),
  Pressable: ({ children, onPress, accessibilityLabel, testID, disabled }: Props) =>
    createElement("button", { onClick: onPress, "aria-label": accessibilityLabel, "data-testid": testID, disabled }, children),
  StyleSheet: { create: <T,>(styles: T) => styles },
  Keyboard: { addListener: () => ({ remove: () => undefined }) },
  useWindowDimensions: () => ({ height: 800, fontScale: 1 }),
}));
const wire = vi.hoisted(() => ({ fail: false, members: [] as { email?: string; name?: string }[], toasts: [] as { text: string; action?: { label: string; onPress: () => void } }[] }));
vi.mock("@/auth", () => {
  const artifacts = { createPageComment, resolvePageComment, pageComments };
  return {
    useArtifacts: () => artifacts,
    useCore: () => ({
      sendFeedback: async (body: unknown) => {
        sent.push(body);
        if (wire.fail) throw new TypeError("Network request failed");
        return { sent: true };
      },
      members: async () => ({ members: wire.members }),
    }),
  };
});
vi.mock("@/sheet", () => ({
  Sheet: ({ visible, children }: { visible: boolean; children: ReactNode }) => (visible ? createElement("div", { role: "dialog" }, children) : null),
  SheetRow: ({ label, onPress }: { label: string; onPress: () => void }) => createElement("button", { onClick: onPress }, label),
}));
vi.mock("@/use-hidden-authors", () => ({
  useHiddenAuthors: () => ({
    hidden: hidden.list,
    hide: (entry: { key: string; label: string; hiddenAt: string }) => { hidden.list = [...hidden.list, entry]; },
    unhide: (key: string) => { hidden.list = hidden.list.filter((e) => e.key !== key); },
  }),
  hiddenAuthors: {
    current: () => hidden.list,
    change: (edit: (list: typeof hidden.list) => typeof hidden.list) => { hidden.list = edit(hidden.list); },
  },
}));
vi.mock("@/reporting", () => ({ device: { appVersion: "1.0.0", appBuild: "1", platform: "ios", osVersion: "26.1" } }));
vi.mock("@/controls", () => ({
  TextInput: ({ value, onChangeText, accessibilityLabel }: Props & { value: string; onChangeText: (text: string) => void }) =>
    createElement("input", {
      value,
      onChange: (e: { target: { value: string } }) => onChangeText(e.target.value),
      "aria-label": accessibilityLabel,
    }),
}));
vi.mock("@/icon", () => ({ Icon: () => null }));
const haptic = vi.hoisted(() => vi.fn());
vi.mock("@/haptics", () => ({ haptic }));
vi.mock("@/toast", () => ({ useToast: () => (toast: (typeof wire.toasts)[number]) => void wire.toasts.push(toast) }));
vi.mock("@/theme", () => ({ font: {}, text: {}, useTheme: () => ({}) }));
vi.mock("@/text-size", () => ({ ACCESSIBILITY_FONT_SCALE: 2, CHROME_FONT_SCALE: 1.3, isAccessibilitySize: () => false }));

const { PageCommentsSheet, usePageComments } = await import("./page-comments");

const comment = (id: string, author: string, mine: boolean): PageComment => ({ id, pageId: "pag_1", author, mine, body: `${author} wrote ${id}`, version: 1, createdAt: "2026-12-09T10:00:00Z" });

let host: HTMLDivElement;
let root: Root;
beforeEach(() => {
  (globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;
  sent.length = 0;
  createPageComment.mockReset();
  resolvePageComment.mockReset();
  pageComments.mockReset();
  hidden.list = [];
  wire.fail = false;
  wire.members = [];
  wire.toasts = [];
  host = document.createElement("div");
  document.body.append(host);
  root = createRoot(host);
});
afterEach(() => {
  act(() => root.unmount());
  host.remove();
});

const render = (comments: PageComment[], props: Partial<ComponentProps<typeof PageCommentsSheet>> = {}) =>
  act(() => root.render(createElement(PageCommentsSheet, { pageId: "pag_1", visible: true, comments, owner: false, onChanged: async () => undefined, onClose: () => undefined, ...props })));
function CommentsScreen({ pageId }: { pageId: string }) {
  const comments = usePageComments(pageId);
  return createElement(PageCommentsSheet, {
    pageId, visible: true, comments: comments.comments, owner: comments.owner,
    readStatus: comments.status, onChanged: comments.reload, onClose: () => undefined,
  });
}
const renderScreen = (pageId = "pag_1") => act(async () => root.render(createElement(CommentsScreen, { pageId })));
const button = (text: string) => [...host.querySelectorAll("button")].find((b) => b.textContent === text);
const input = () => host.querySelector("input") as HTMLInputElement;
const typeDraft = (text: string) =>
  act(() => {
    const field = input();
    Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!.call(field, text);
    field.dispatchEvent(new Event("input", { bubbles: true }));
  });
const send = () => act(async () => host.querySelector<HTMLButtonElement>("button[aria-label=Send]")!.click());

describe("a page's comments", () => {
  it("offers Report only on someone else's comment", () => {
    render([comment("pcm_1", "Me", true)]);
    expect(host.querySelector("[data-testid=comment-more]")).toBeNull();
    render([comment("pcm_1", "Me", true), comment("pcm_2", "Bo", false)]);
    const more = host.querySelectorAll("[data-testid=comment-more]");
    expect(more).toHaveLength(1);
    expect(more[0]!.getAttribute("aria-label")).toBe("More for Bo comment");
  });

  it("reports a comment with its words and author", async () => {
    render([comment("pcm_2", "Bo", false)]);
    act(() => (host.querySelector("[data-testid=comment-more]") as HTMLButtonElement).click());
    act(() => button("Report")!.click());
    await act(async () => button("Offensive or harmful")!.click());
    expect(sent).toHaveLength(1);
    expect(sent[0]).toMatchObject({ category: "report", answer: { reason: "offensive", text: "Bo wrote pcm_2" } });
    expect((sent[0] as { message: string }).message).toContain("Kind: comment\nId: pcm_2\nPage: pag_1");
  });

  it("hides comments from a person and tells the team", async () => {
    render([comment("pcm_2", "Bo", false)]);
    act(() => (host.querySelector("[data-testid=comment-more]") as HTMLButtonElement).click());
    await act(async () => button("Hide comments from this person")!.click());
    expect(hidden.list.map((e) => e.key)).toEqual(["person:bo"]);
    expect(hidden.list[0]).toMatchObject({ report: "sent" });
    expect(sent[0]).toMatchObject({ category: "report", answer: { reason: "other" } });
    expect((sent[0] as { message: string }).message).toContain("Reason: blocked");
  });

  it("keys a commenter who is a member by email, so their shares are hidden too", async () => {
    wire.members = [{ email: "bo@acme.example", name: "Bo" }];
    render([comment("pcm_2", "Bo", false)]);
    await act(async () => (host.querySelector("[data-testid=comment-more]") as HTMLButtonElement).click());
    await act(async () => button("Hide comments from this person")!.click());
    expect(hidden.list[0]).toMatchObject({ key: "person:bo@acme.example", aliases: ["person:bo"] });
  });

  it("still hides when the report fails, says it did not send, and sends it again on Try again", async () => {
    wire.fail = true;
    render([comment("pcm_2", "Bo", false)]);
    act(() => (host.querySelector("[data-testid=comment-more]") as HTMLButtonElement).click());
    await act(async () => button("Hide comments from this person")!.click());
    expect(hidden.list[0]).toMatchObject({ key: "person:bo", report: "failed", unsent: { kind: "comment", id: "pcm_2" } });
    const failed = wire.toasts.find((t) => t.action?.label === "Try again")!;
    expect(failed.text).toMatch(/could not be sent/);
    wire.fail = false;
    await act(async () => failed.action!.onPress());
    expect(sent).toHaveLength(2);
    expect(hidden.list[0]).toMatchObject({ report: "sent" });
    expect(hidden.list[0]!.unsent).toBeUndefined();
  });

  it.each([2, 1])("sends the saved reply to its thread when Comments reopens on v%i", async (version) => {
    const comments = [{ ...comment("pcm_1", "Bo", false), version: 2 }];
    render(comments, { owner: true, version: 2 });
    act(() => button("Reply")!.click());
    typeDraft("My reply");
    render(comments, { owner: true, version: 2, visible: false });
    render(comments, { owner: true, version });
    expect(input().value).toBe("My reply");
    await send();
    expect(createPageComment.mock.calls).toStrictEqual([["pag_1", { body: "My reply", threadId: "pcm_1" }]]);
    expect(input().value).toBe("");
    expect(input().getAttribute("aria-label")).toBe("Comment");
  });

  const target = comment("pcm_1", "Bo", false);
  it.each([
    { reason: "missing", pageId: "pag_1", current: [] },
    { reason: "resolved", pageId: "pag_1", current: [{ ...target, resolvedAt: target.createdAt }] },
    { reason: "on another page", pageId: "pag_2", current: [{ ...target, pageId: "pag_2" }] },
  ])("keeps the reply without sending it while its thread is $reason", async ({ pageId, current }) => {
    const comments = [target];
    render(comments);
    act(() => button("Reply")!.click());
    typeDraft("My reply");
    render(comments, { visible: false });
    render(current, { pageId });
    await send();
    expect(createPageComment).not.toHaveBeenCalled();
    render(comments);
    expect(input().value).toBe("My reply");
    await send();
    expect(createPageComment).toHaveBeenCalledWith("pag_1", { body: "My reply", threadId: "pcm_1" });
  });

  it("lets the author start a new comment after clearing an unavailable reply", async () => {
    render([target]);
    act(() => button("Reply")!.click());
    typeDraft("My reply");
    render([target], { visible: false });
    render([], { version: 2 });
    typeDraft("");
    typeDraft("New comment");
    await send();
    expect(createPageComment).toHaveBeenCalledWith("pag_1", { body: "New comment", version: 2 });
  });

  it("lets an empty Reply dismissal return to a root comment", async () => {
    const threads = [comment("pcm_1", "Me", true)];
    render(threads, { owner: true, version: 2 });
    act(() => button("Reply")!.click());
    expect(input().getAttribute("aria-label")).toBe("Reply");
    render(threads, { owner: true, version: 2, visible: false });
    render(threads, { owner: true, version: 2, visible: true });
    expect(input().getAttribute("aria-label")).toBe("Comment");
    typeDraft("New comment");
    await send();
    expect(createPageComment).toHaveBeenCalledWith("pag_1", { body: "New comment", version: 2 });
  });
});

describe("reading a page's comments", () => {
  const thread = comment("pcm_1", "Bo", false);
  const populated = { comments: [thread], owner: true };
  const retry = () => act(async () => button("Try again")!.click());

  it("distinguishes pending and failed reads from a successful empty view", async () => {
    const initial = Promise.withResolvers<PageComments>();
    pageComments.mockReturnValueOnce(initial.promise).mockResolvedValueOnce({ comments: [], owner: true });
    await renderScreen();
    expect(host.textContent).not.toContain("No comments in this view.");
    await act(async () => initial.reject(new Error("503")));
    expect(host.textContent).toContain("Couldn’t load comments.");
    expect(host.textContent).not.toContain("No comments in this view.");
    await retry();
    expect(pageComments.mock.calls).toEqual([["pag_1"], ["pag_1"]]);
    expect(host.textContent).toContain("No comments in this view.");
    expect(host.textContent).not.toContain("Couldn’t load comments.");
  });

  it("restores the thread and owner actions after one retry", async () => {
    const next = Promise.withResolvers<PageComments>();
    pageComments.mockRejectedValueOnce(new Error("503")).mockReturnValueOnce(next.promise);
    await renderScreen();
    expect(host.textContent).toContain("Couldn’t load comments.");
    expect(host.textContent).not.toContain("No comments in this view.");
    await retry();
    expect(button("Try again")).toBeUndefined();
    await act(async () => next.resolve(populated));
    expect(host.textContent).toContain(thread.body);
    expect(button("Resolve")).toBeTruthy();
    expect(host.textContent).not.toContain("Couldn’t load comments.");
    expect(createPageComment).not.toHaveBeenCalled();
  });

  it.each(["success", "failure"])("ignores a late %s from the previous page", async (outcome) => {
    const first = Promise.withResolvers<PageComments>();
    const current = { ...comment("pcm_2", "Cid", false), pageId: "pag_2" };
    pageComments.mockReturnValueOnce(first.promise).mockResolvedValueOnce({ comments: [current], owner: false });
    await renderScreen();
    await renderScreen("pag_2");
    await act(async () => outcome === "success" ? first.resolve(populated) : first.reject(new Error("503")));
    expect(host.textContent).toContain(current.body);
    expect(host.textContent).not.toContain(thread.body);
    expect(button("Resolve")).toBeUndefined();
    expect(button("Try again")).toBeUndefined();
  });

  it.each(["success", "failure"])("ignores a late write %s after navigation", async (outcome) => {
    const create = Promise.withResolvers<object>();
    createPageComment.mockReturnValueOnce(create.promise);
    pageComments.mockResolvedValueOnce(populated).mockRejectedValueOnce(new Error("503"));
    await renderScreen();
    typeDraft("A comment");
    await send();
    await renderScreen("pag_2");
    expect(input().value).toBe("");
    typeDraft("New draft");
    await act(async () => outcome === "success" ? create.resolve({}) : create.reject(new Error("Old error")));
    expect(input().value).toBe("New draft");
    expect(host.textContent).not.toContain("Old error");
    expect(pageComments.mock.calls).toEqual([["pag_1"], ["pag_2"]]);
    expect(host.textContent).not.toContain(thread.body);
    expect(host.textContent).toContain("Couldn’t load comments.");
  });

  it("keeps edits made after Send when the page changes before the reply finishes", async () => {
    const create = Promise.withResolvers<object>();
    createPageComment.mockReturnValueOnce(create.promise);
    pageComments.mockResolvedValue(populated);
    await renderScreen();
    act(() => button("Reply")!.click());
    typeDraft("Sent");
    await send();
    typeDraft("Next reply");
    await renderScreen("pag_2");
    await act(async () => create.reject(new Error("Old error")));
    await renderScreen();
    expect(input().value).toBe("Next reply");
    expect(input().getAttribute("aria-label")).toBe("Reply");
  });

  it("does not announce a write after the sheet unmounts", async () => {
    const create = Promise.withResolvers<object>();
    createPageComment.mockReturnValueOnce(create.promise);
    pageComments.mockResolvedValueOnce(populated);
    await renderScreen();
    typeDraft("A comment");
    await send();
    await act(async () => root.render(null));
    haptic.mockClear();
    await act(async () => create.resolve({}));
    expect(haptic).not.toHaveBeenCalled();
  });

  it("recognizes a successful send even before the initial read completes", async () => {
    const initial = Promise.withResolvers<PageComments>();
    pageComments.mockReturnValueOnce(initial.promise).mockRejectedValueOnce(new Error("503"))
      .mockRejectedValueOnce(new Error("503"));
    await renderScreen();
    typeDraft("My comment");
    await send();
    await act(async () => initial.resolve(populated));
    expect(host.textContent).not.toContain(thread.body);
    expect(host.textContent).toContain("Couldn’t refresh comments.");
    expect(input().value).toBe("");
    await retry();
    expect(host.textContent).toContain("Couldn’t refresh comments.");
    expect(createPageComment).toHaveBeenCalledTimes(1);
  });

  it("keeps the snapshot, clears the draft, and reports a failed refresh separately", async () => {
    const reply = { ...comment("pcm_2", "Me", true), threadId: thread.id };
    pageComments.mockResolvedValueOnce(populated).mockRejectedValueOnce(new Error("503"))
      .mockResolvedValueOnce({ comments: [thread, reply], owner: true });
    await renderScreen();
    act(() => button("Reply")!.click());
    typeDraft(reply.body);
    await send();
    expect(input().value).toBe("");
    expect(host.textContent).toContain(thread.body);
    expect(host.textContent).toContain("Couldn’t refresh comments.");
    expect(host.textContent).not.toContain("503");
    await retry();
    expect(pageComments).toHaveBeenCalledTimes(3);
    expect(createPageComment.mock.calls).toStrictEqual([["pag_1", { body: reply.body, threadId: thread.id }]]);
    expect(host.textContent).toContain(reply.body);
    expect(host.textContent).not.toContain("Couldn’t refresh comments.");
  });

  it("reports a failed refresh after Resolve without repeating the mutation", async () => {
    pageComments.mockResolvedValueOnce(populated).mockRejectedValueOnce(new Error("503"))
      .mockResolvedValueOnce({ comments: [{ ...thread, resolvedAt: thread.createdAt }], owner: true });
    await renderScreen();
    await act(async () => button("Resolve")!.click());
    expect(host.textContent).toContain("Couldn’t refresh comments.");
    await retry();
    expect(resolvePageComment.mock.calls).toEqual([["pag_1", thread.id, true]]);
    expect(host.textContent).toContain("No comments in this view.");
  });

  it("keeps a write failure separate from a refresh failure", async () => {
    pageComments.mockResolvedValueOnce(populated);
    createPageComment.mockRejectedValueOnce(new Error("The comment did not save."));
    await renderScreen();
    typeDraft("My comment");
    await send();
    expect(pageComments).toHaveBeenCalledTimes(1);
    expect(host.textContent).toContain("The comment did not save.");
    expect(host.textContent).not.toContain("Couldn’t refresh comments.");
    expect(input().value).toBe("My comment");
  });

  it("filters hidden authors from the read", async () => {
    hidden.list = [{ key: "person:bo", label: "Bo", hiddenAt: "2026-12-09T10:00:00Z" }];
    pageComments.mockResolvedValueOnce({
      comments: [comment("pcm_1", "Bo", false), comment("pcm_2", "Cy", false)],
      owner: false,
    });
    await renderScreen();
    expect(host.textContent).toContain("Cy wrote pcm_2");
    expect(host.textContent).not.toContain("Bo wrote pcm_1");
  });
});
