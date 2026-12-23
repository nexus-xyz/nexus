import type { MemberSummary, PageComment, PageComments, PagePin } from "@nexus/kit";
import { useEffect, useMemo, useRef, useState } from "react";
import { Keyboard, Pressable, ScrollView, StyleSheet, Text, View, useWindowDimensions } from "react-native";
import { ago, spokenAgo } from "@/ago";
import { useArtifacts, useCore } from "@/auth";
import { TextInput } from "@/controls";
import type { DocCommentAnchor } from "@/doc-comment-anchor";
import { haptic } from "@/haptics";
import { commentHideTarget, commenterEmail, visibleComments } from "@/hidden-authors";
import { Icon } from "@/icon";
import { initialsOf, openThreads, threadsOf, type Thread } from "@/library";
import { WHAT_IS_SENT_CONTENT, commentReportTarget } from "@/report";
import { ReportChoices, useContentReport } from "@/report-sheet";
import { Sheet, SheetRow } from "@/sheet";
import { useToast } from "@/toast";
import { hiddenAuthors, useHiddenAuthors } from "@/use-hidden-authors";
import { font, text, useTheme, type Theme } from "@/theme";
import { ACCESSIBILITY_FONT_SCALE, CHROME_FONT_SCALE, isAccessibilitySize } from "@/text-size";

type ReadStatus = "loading" | "ready" | { error: string; retry: () => Promise<void> };

type CommentsState = {
  pageId: string;
  client: ReturnType<typeof useArtifacts>;
  data?: PageComments;
  status: ReadStatus;
  reload: () => Promise<void>;
};

/** A page's comments, read when the page opens and again after a change: the bar counts the open threads. */
export function usePageComments(pageId: string | undefined) {
  const artifacts = useArtifacts();
  const [state, setState] = useState<CommentsState>();
  useEffect(() => {
    if (!pageId) {
      setState(undefined);
      return;
    }
    let live = true;
    let latest = 0;
    let data: PageComments | undefined;
    // A write can finish while an earlier read is pending. Only the newest read can update this page.
    const read = async (afterWrite: boolean) => {
      if (!live) return;
      const request = ++latest;
      const update = (status: ReadStatus) => setState({ pageId, client: artifacts, data, status, reload: () => read(true) });
      update("loading");
      try {
        const result = await artifacts.pageComments(pageId);
        if (!live || request !== latest) return;
        data = result;
        update("ready");
      } catch {
        // A failed refresh must not turn a successful write into a send error.
        if (!live || request !== latest) return;
        const error = afterWrite ? "Couldn’t refresh comments." : "Couldn’t load comments.";
        update({ error, retry: () => read(afterWrite) });
      }
    };
    void read(false);
    return () => { live = false; };
  }, [artifacts, pageId]);
  // Comments from people the reader hid go at once, everywhere the page shows them (`hidden-authors.ts`).
  const { hidden } = useHiddenAuthors();
  const current = state && state.pageId === pageId && state.client === artifacts ? state : undefined;
  const data = current?.data;
  const shown = useMemo(() => visibleComments(data?.comments ?? [], hidden), [data, hidden]);
  return {
    comments: shown, owner: data?.owner ?? false, available: !!data, open: openThreads(shown),
    status: current?.status ?? "loading", reload: current?.reload ?? (async () => undefined),
  };
}

/** The keyboard's height while it is up, else 0. */
function useKeyboardHeight() {
  const [height, setHeight] = useState(0);
  useEffect(() => {
    const shown = Keyboard.addListener("keyboardDidShow", (e) => setHeight(e.endCoordinates.height));
    const hidden = Keyboard.addListener("keyboardDidHide", () => setHeight(0));
    return () => {
      shown.remove();
      hidden.remove();
    };
  }, []);
  return height;
}

/** Room for the sheet's title, the field and the status bar above the threads, which take what is left. */
const CHROME = 260;

/**
 * A page's comments in a sheet (brand v5's P20 Comment): each open thread with its passage on top, marked, then who
 * wrote what and when; Reply answers a thread, Resolve closes it (yours, or any when the page is yours). The field at
 * the foot adds a comment, or a reply once Reply is tapped. The phone never underlines in the page itself: the page
 * runs sandboxed, as in Nexus UI, so a passage is shown here, quoted.
 */
export function PageCommentsSheet({
  pageId,
  version,
  anchor,
  pinnedPoint,
  initialThread,
  onOpenVersion,
  onLocate,
  visible,
  comments,
  owner,
  writable = true,
  readStatus = "ready",
  onChanged,
  onClose,
}: {
  pageId: string;
  /** The version on screen, which a new comment is about. */
  version?: number;
  anchor?: DocCommentAnchor;
  pinnedPoint?: PagePin;
  initialThread?: string;
  onOpenVersion?: (version: number) => void;
  onLocate?: (anchor: DocCommentAnchor) => void;
  visible: boolean;
  comments: PageComment[];
  owner: boolean;
  writable?: boolean;
  readStatus?: ReadStatus;
  onChanged: () => Promise<void>;
  onClose: () => void;
}) {
  const artifacts = useArtifacts();
  const theme = useTheme();
  const { height, fontScale } = useWindowDimensions();
  // Half the screen for the threads; less while the keyboard is up, so the field stays above it.
  const keyboard = useKeyboardHeight();
  // At the accessibility text sizes the threads take more of the screen: half would show a comment or two.
  const share = isAccessibilitySize(fontScale) ? 0.62 : 0.5;
  const threadsHeight = keyboard ? Math.max(48, Math.min(height * share, height - keyboard - CHROME - 88)) : height * share;
  const [draft, setDraft] = useState("");
  const [replyTo, setReplyTo] = useState<Thread | null>(null);
  const [busy, setBusy] = useState(false);
  const [problem, setProblem] = useState<string | null>(null);
  const [filter, setFilter] = useState<"Open" | "Resolved" | "All">("Open");
  const [focused, setFocused] = useState<string>();
  // Someone else's comment, with its menu (Report, Hide) or its report step in place of the threads.
  const [acting, setActing] = useState<{ comment: PageComment; step: "menu" | "report" } | null>(null);
  const reporting = useContentReport();
  const toast = useToast();
  const resetReport = reporting.reset;
  // The organization's members, read once a comment's menu opens: a commenter is named, and Hide keys on their email.
  const core = useCore();
  const [members, setMembers] = useState<MemberSummary[]>();
  const menuOpen = Boolean(acting);
  useEffect(() => {
    if (!menuOpen || members) return;
    let live = true;
    Promise.resolve()
      .then(() => core.members())
      .then((r) => { if (live) setMembers(r.members); }, () => { if (live) setMembers([]); });
    return () => { live = false; };
  }, [core, menuOpen, members]);
  /** A hide whose report did not send: say so, with Try again. */
  const tellFailed = (key: string) =>
    toast({
      text: "Hidden. The report to Nexus's team could not be sent.",
      haptic: "error",
      action: {
        label: "Try again",
        onPress: () => {
          const entry = hiddenAuthors.current().find((e) => e.key === key);
          if (!entry) return;
          void reporting.retry(entry).then((sent) => (sent ? toast({ text: "Reported. Thanks for telling us.", icon: "flag" }) : tellFailed(key)));
        },
      },
    });
  useEffect(() => {
    if (!visible) return;
    setActing(null);
    resetReport();
    setFocused(initialThread);
    if (initialThread) setFilter("All");
    setProblem(null);
  }, [visible, initialThread, resetReport]);
  const threads = threadsOf(comments);
  const shown = threads.filter((thread) => filter === "All" || (filter === "Resolved") === Boolean(thread.root.resolvedAt));
  const position = shown.findIndex((thread) => thread.root.id === focused);
  const pick = (thread: Thread) => {
    haptic("selection");
    setFocused(thread.root.id);
    const { quote, prefix, suffix } = thread.root;
    if (quote) onLocate?.({ quote, prefix, suffix });
  };

  // A write on a previous page must not clear this page's draft or show its error here.
  const write = useRef<{ clearOnSave: boolean } | null>(null);
  useEffect(() => () => { write.current = null; }, []);
  const clearDraft = () => {
    setDraft("");
    setReplyTo(null);
  };
  useEffect(() => {
    // Do not offer a submitted draft for sending on another page.
    if (write.current?.clearOnSave) clearDraft();
    write.current = null;
    setBusy(false);
    setProblem(null);
  }, [artifacts, pageId]);
  const run = async (work: () => Promise<unknown>, clearOnSave = false) => {
    if (write.current) return;
    const request = { clearOnSave };
    write.current = request;
    setBusy(true);
    setProblem(null);
    try {
      await work();
      if (request !== write.current) return;
      if (request.clearOnSave) {
        request.clearOnSave = false;
        clearDraft();
      }
      haptic("success");
      await onChanged();
    } catch (error) {
      if (request !== write.current) return;
      haptic("error");
      setProblem(error instanceof Error ? error.message : "Couldn’t save the change.");
    } finally {
      if (request === write.current) {
        write.current = null;
        setBusy(false);
      }
    }
  };
  const canReply = !replyTo || (replyTo.root.pageId === pageId && threads.some(({ root }) =>
    root.pageId === pageId && root.id === replyTo.root.id && !root.resolvedAt));
  const body = draft.trim();
  // Keep a draft with its thread across versions. Cancel an empty reply on dismissal or if the thread disappears.
  useEffect(() => {
    if (!body && (!visible || !canReply)) setReplyTo(null);
  }, [body, visible, canReply]);
  const canSend = writable && !!body && !busy && canReply;
  const send = () => {
    if (!canSend) return;
    haptic("tap");
    const target = replyTo ? { threadId: replyTo.root.id } : { version, ...anchor, pin: pinnedPoint };
    void run(() => artifacts.createPageComment(pageId, { body, ...target }), true);
  };
  const resolve = (thread: Thread, resolved: boolean) => run(() => artifacts.resolvePageComment(pageId, thread.root.id, resolved));

  return (
    // Solid: it opens over the page, whose white would show through glass.
    <Sheet visible={visible} onClose={onClose} solid>
      {acting?.step === "report" ? (
        <ReportChoices
          heading="Report this comment"
          what={WHAT_IS_SENT_CONTENT}
          busy={reporting.busy}
          problem={reporting.problem}
          onPick={(reason) =>
            reporting.report(commentReportTarget(acting.comment), reason, () => {
              setActing(null);
              toast({ text: "Reported. Thanks for telling us.", icon: "flag" });
            })
          }
          onCancel={() => setActing(null)}
        />
      ) : acting ? (
        <>
          <Text style={[styles.title, { color: theme.foreground }]} accessibilityRole="header" maxFontSizeMultiplier={CHROME_FONT_SCALE}>
            {acting.comment.author ? `Comment by ${acting.comment.author}` : "Comment"}
          </Text>
          <Text style={[styles.quote, styles.acting, { color: theme.muted, borderLeftColor: theme.mark }]} numberOfLines={3}>{acting.comment.body}</Text>
          <SheetRow label="Report" tone="danger" onPress={() => { reporting.reset(); setActing({ comment: acting.comment, step: "report" }); }} />
          <SheetRow
            label="Hide comments from this person"
            tone="danger"
            onPress={() => {
              // Keyed by email when a member has this name, so the entry also hides their shared chats and pages.
              const entry = commentHideTarget({ ...acting.comment, email: commenterEmail(acting.comment.author, members ?? []) });
              setActing(null);
              if (!entry) return;
              toast({ text: "Comments hidden", icon: "check", action: { label: "Undo", onPress: () => reporting.unhide(entry.key) } });
              void reporting.block(commentReportTarget(acting.comment), entry).then((sent) => {
                if (!sent) tellFailed(entry.key);
              });
            }}
          />
          <SheetRow label="Cancel" tone="muted" onPress={() => setActing(null)} />
        </>
      ) : <>
      <Text style={[styles.title, { color: theme.foreground }]} accessibilityRole="header" maxFontSizeMultiplier={CHROME_FONT_SCALE}>
        Comments
      </Text>
      <View accessibilityRole="tablist" style={styles.filters}>
        {(["Open", "Resolved", "All"] as const).map((choice) => (
          <Pressable key={choice} accessibilityRole="button" accessibilityState={{ selected: filter === choice }}
            style={[styles.filter, filter === choice && { backgroundColor: theme.fill }]}
            onPress={() => { haptic("selection"); setFilter(choice); setFocused(undefined); }}>
            <Text style={[styles.action, { color: filter === choice ? theme.foreground : theme.muted }]}>{choice}</Text>
          </Pressable>
        ))}
      </View>
      {shown.length > 1 && <View style={styles.filters}>
        <Pressable accessibilityRole="button" accessibilityLabel="Previous thread" style={styles.filter}
          onPress={() => pick(shown[position < 0 ? shown.length - 1 : (position + shown.length - 1) % shown.length]!)}>
          <Text style={[styles.action, { color: theme.foreground }]}>Previous</Text>
        </Pressable>
        <Pressable accessibilityRole="button" accessibilityLabel="Show all threads" style={styles.filter} onPress={() => setFocused(undefined)}>
          <Text style={[styles.action, { color: theme.muted }]}>{position < 0 ? shown.length + " threads" : (position + 1) + " of " + shown.length}</Text>
        </Pressable>
        <Pressable accessibilityRole="button" accessibilityLabel="Next thread" style={styles.filter}
          onPress={() => pick(shown[(position + 1) % shown.length]!)}>
          <Text style={[styles.action, { color: theme.foreground }]}>Next</Text>
        </Pressable>
      </View>}
      <ScrollView style={{ maxHeight: threadsHeight }} contentContainerStyle={styles.threads} keyboardShouldPersistTaps="handled">
        {readStatus === "ready" && !shown.length && <Text style={[styles.note, { color: theme.muted }]}>No comments in this view.</Text>}
        {(position < 0 ? shown : [shown[position]!]).map((thread) => (
          <ThreadView
            key={thread.root.id}
            thread={thread}
            theme={theme}
            canResolve={writable && (owner || thread.root.mine)}
            replying={replyTo?.root.id === thread.root.id}
            onLocate={onLocate && thread.root.quote ? () => pick(thread) : undefined}
            onOpenVersion={onOpenVersion && thread.root.pin && version !== thread.root.version
              ? () => onOpenVersion(thread.root.version) : undefined}
            onReply={!writable || thread.root.resolvedAt ? undefined : () => { haptic("selection"); setReplyTo(thread); }}
            onResolve={thread.root.resolvedAt ? undefined : () => resolve(thread, true)}
            onReopen={thread.root.resolvedAt ? () => resolve(thread, false) : undefined}
            onCommentMore={(comment) => { haptic("selection"); setActing({ comment, step: "menu" }); }}
          />
        ))}
      </ScrollView>
      {pinnedPoint && !replyTo && <Text style={[styles.note, { color: theme.muted }]}>Pin on v{version}</Text>}
      {anchor && !replyTo && <Text style={[styles.quote, { color: theme.muted, borderLeftColor: theme.mark }]} numberOfLines={2}>{anchor.quote}</Text>}
      {typeof readStatus === "object" && (
        <View style={styles.readError}>
          <Text accessibilityLiveRegion="polite" style={[styles.action, styles.grow, { color: theme.danger }]}>
            {readStatus.error}
          </Text>
          <Pressable accessibilityRole="button" onPress={readStatus.retry} style={styles.threadAction}>
            <Text style={[styles.action, { color: theme.primary }]}>Try again</Text>
          </Pressable>
        </View>
      )}
      {problem ? <Text style={[styles.note, { color: theme.danger }]}>{problem}</Text> : null}
      {writable && (
        <View style={[styles.field, { backgroundColor: theme.fill }]}>
          <TextInput
            style={[styles.input, { color: theme.foreground }]}
            value={draft}
            onChangeText={(value) => {
              if (write.current) write.current.clearOnSave = false;
              setDraft(value);
            }}
            placeholder={replyTo ? `Reply to ${replyTo.root.author ?? "the thread"}` : "Add a comment"}
            placeholderTextColor={theme.muted}
            multiline
            // The field stops at the first accessibility size: past it, it would crowd out the threads it answers.
            maxFontSizeMultiplier={ACCESSIBILITY_FONT_SCALE}
            accessibilityLabel={replyTo ? "Reply" : "Comment"}
          />
          <Pressable
            onPress={send}
            disabled={!canSend}
            style={[styles.send, { backgroundColor: theme.primary }, !canSend && styles.idle]}
            hitSlop={6}
            accessibilityRole="button"
            accessibilityLabel="Send"
          >
            <Icon name="send" size={15} color={theme.onPrimary} />
          </Pressable>
        </View>
      )}
      </>}
    </Sheet>
  );
}

/** A thread: its passage, marked; each comment with who and when; Reply and Resolve, or Reopen when resolved. */
function ThreadView({
  thread,
  theme,
  canResolve,
  replying,
  onReply,
  onResolve,
  onReopen,
  onLocate,
  onOpenVersion,
  onCommentMore,
}: {
  thread: Thread;
  theme: Theme;
  canResolve: boolean;
  replying?: boolean;
  onReply?: () => void;
  onResolve?: () => void;
  onReopen?: () => void;
  onOpenVersion?: () => void;
  onLocate?: () => void;
  onCommentMore?: (comment: PageComment) => void;
}) {
  return (
    <View style={[styles.thread, thread.root.resolvedAt ? styles.faded : null]}>
      {thread.root.quote ? (
        <Text style={[styles.quote, { color: theme.muted, borderLeftColor: theme.mark }]} numberOfLines={3}>
          {thread.root.quote}
        </Text>
      ) : null}
      {[thread.root, ...thread.replies].map((c) => (
        <View key={c.id} style={styles.commentRow}>
        <View style={[styles.comment, styles.grow]} accessible accessibilityLabel={`${c.mine ? "You" : (c.author ?? "Someone")}, ${spokenAgo(c.createdAt)}: ${c.body}`}>
          <View style={styles.byline}>
            <View style={[styles.avatar, { backgroundColor: theme.fill }]}>
              <Text style={[styles.avatarText, { color: theme.foreground }]} allowFontScaling={false}>
                {initialsOf(c.author)}
              </Text>
            </View>
            <Text style={[styles.author, { color: theme.foreground }]} numberOfLines={1}>
              {c.mine ? "You" : (c.author ?? "Someone")}
            </Text>
            <Text style={[styles.when, { color: theme.muted }]}>{ago(c.createdAt)}</Text>
          </View>
          <Text style={[styles.body, { color: theme.foreground }]}>{c.body}</Text>
        </View>
        {/* Someone else's comment: Report, or hide this person's comments (App Review 1.2 and 4.7.1). */}
        {!c.mine && onCommentMore ? (
          <Pressable
            onPress={() => onCommentMore(c)}
            style={styles.more}
            accessibilityRole="button"
            accessibilityLabel={`More for ${c.author ?? "this"} comment`}
            accessibilityHint="Report this comment or hide comments from this person"
            testID="comment-more"
          >
            <Icon name="more" size={16} color={theme.muted} />
          </Pressable>
        ) : null}
        </View>
      ))}
      <View style={styles.actions}>
        {onOpenVersion && (
          <Pressable onPress={onOpenVersion} style={styles.threadAction} accessibilityRole="button">
            <Text style={[styles.action, { color: theme.muted }]}>Made on v{thread.root.version}</Text>
          </Pressable>
        )}
        {onLocate && (
          <Pressable onPress={onLocate} style={styles.threadAction} accessibilityRole="button">
            <Text style={[styles.action, { color: theme.muted }]}>Show passage</Text>
          </Pressable>
        )}
        {onReply ? (
          <Pressable onPress={onReply} style={styles.threadAction} accessibilityRole="button" accessibilityState={{ selected: !!replying }}>
            <Text style={[styles.action, { color: replying ? theme.foreground : theme.muted }]}>Reply</Text>
          </Pressable>
        ) : null}
        {canResolve && onResolve ? (
          <Pressable onPress={onResolve} style={styles.threadAction} accessibilityRole="button">
            <Text style={[styles.action, { color: theme.muted }]}>Resolve</Text>
          </Pressable>
        ) : null}
        {canResolve && onReopen ? (
          <Pressable onPress={onReopen} style={styles.threadAction} accessibilityRole="button">
            <Text style={[styles.action, { color: theme.muted }]}>Reopen</Text>
          </Pressable>
        ) : null}
      </View>
    </View>
  );
}

// The board's sheet (P20 Comment): 20 pt in; the passage 15/22 beside a 2 pt mark (text-2, not the board's text-3,
// which the glass over a white page washes out); a comment's byline 15 pt
// with a 22 pt avatar, its words 17/24 under it, 30 pt in; the field a 44 pt pill with a 32 pt send.
const styles = StyleSheet.create({
  filters: { flexDirection: "row", gap: 4, paddingHorizontal: 12 },
  filter: { flex: 1, minHeight: 44, justifyContent: "center", alignItems: "center", borderRadius: 12, paddingHorizontal: 6 },
  threadAction: { minHeight: 44, justifyContent: "center", paddingHorizontal: 6 },
  title: { fontFamily: font.medium, fontSize: 20, lineHeight: 25, paddingHorizontal: 20, paddingTop: 8, paddingBottom: 4 },
  threads: { paddingHorizontal: 20, paddingVertical: 8, gap: 20 },
  thread: { gap: 12 },
  faded: { opacity: 0.6 },
  quote: { ...text.secondary, fontFamily: font.regular, lineHeight: 22, paddingLeft: 12, borderLeftWidth: 2 },
  comment: { gap: 6 },
  commentRow: { flexDirection: "row", alignItems: "flex-start" },
  readError: { flexDirection: "row", alignItems: "center", paddingHorizontal: 20 },
  grow: { flex: 1 },
  more: { width: 44, height: 44, marginTop: -11, marginRight: -12, alignItems: "center", justifyContent: "center" },
  acting: { marginHorizontal: 20, marginBottom: 8 },
  byline: { flexDirection: "row", alignItems: "center", gap: 8 },
  avatar: { width: 22, height: 22, borderRadius: 11, alignItems: "center", justifyContent: "center" },
  avatarText: { fontFamily: font.medium, fontSize: 9 },
  author: { ...text.secondary, fontFamily: font.medium, flexShrink: 1 },
  when: { ...text.secondary, fontFamily: font.regular },
  body: { fontFamily: font.regular, fontSize: 17, lineHeight: 24, paddingLeft: 30 },
  actions: { flexDirection: "row", flexWrap: "wrap", columnGap: 20, rowGap: 6, paddingLeft: 30 },
  action: { ...text.sm, fontFamily: font.medium },
  resolvedToggle: { minHeight: 44, justifyContent: "center" },
  note: { ...text.sm, fontFamily: font.regular, paddingHorizontal: 20, paddingVertical: 6 },
  field: { flexDirection: "row", alignItems: "flex-end", gap: 8, marginHorizontal: 16, marginTop: 8, marginBottom: 8, minHeight: 44, paddingLeft: 16, paddingRight: 6, paddingVertical: 6, borderRadius: 22 },
  input: { ...text.body, fontFamily: font.regular, flex: 1, maxHeight: 110, paddingVertical: 4 },
  send: { width: 32, height: 32, borderRadius: 16, alignItems: "center", justifyContent: "center" },
  idle: { opacity: 0.3 },
});
