import { botRouteMissing, botsOn, CoreError, type BotDetail, type BotRunCard } from "@nexus/kit";
import { router, Stack, useFocusEffect } from "expo-router";
import { useCallback, useEffect, useRef, useState } from "react";
import { ActivityIndicator, Pressable, ScrollView, StyleSheet, Text, useColorScheme, View } from "react-native";
import { KeyboardAvoidingView } from "react-native-keyboard-controller";
import { useSafeAreaInsets } from "react-native-safe-area-context";
import { useCore } from "@/auth";
import { LOOKS, LOOK_LABELS, lookOf, nextLook, type LookKey } from "@/bot-look";
import { BotMark } from "@/bot-mark";
import { BOT_AGENTS, newBotRequest, type BotAgent, type BotOwner } from "@/bot-new";
import { botPausedLine, botsErrorLine, pauseByHand, botsUnavailable, keepMark, rowMark } from "@/bot-open";
import { BotProfile } from "@/bot-profile-screen";
import { closeStep, type BotView } from "@/bot-view";
import { botRows, type BotRow } from "@/bot-rows";
import { said } from "@/bot-said";
import { TextInput } from "@/controls";
import { haptic } from "@/haptics";
import { Icon } from "@/icon";
import { font, text, useTheme } from "@/theme";

/**
 * The phone's Bots section, in the desktop's shape: a list with a plus, then one bot's chat.
 * The bot routes run only after `botsOn`. The screen does not call Gateway itself.
 * Make a bot posts name, job, owner, and agent. Gateway fills the rest.
 * This route is a stack screen. `ScreenKeyboardAvoidingView` reads the drawer and throws when there is none.
 */

type Marked = BotRow & { mark: ReturnType<typeof rowMark> };
type Listed = Marked & { routeMissing: boolean };

function statusOf(error: unknown): number {
  return error instanceof CoreError ? error.status : 0;
}

export function BotScreen() {
  const core = useCore();
  const theme = useTheme();
  const dark = useColorScheme() === "dark";
  const insets = useSafeAreaInsets();
  const gen = useRef(0);
  const flight = useRef(0);
  const opening = useRef(false);
  const posting = useRef(false);
  const creatingBot = useRef(false);
  const page = useRef<string | null>(null);
  const [view, setView] = useState<BotView>({ kind: "loading" });
  const [listNotice, setListNotice] = useState<string | null>(null);
  const [roster, setRoster] = useState<Marked[]>([]);
  const [now, setNow] = useState(() => Date.now());
  const [sessionId, setSessionId] = useState<string | null>(null);
  const [cards, setCards] = useState<BotRunCard[]>([]);
  const [runNotice, setRunNotice] = useState<string | null>(null);
  const [sendNotice, setSendNotice] = useState<string | null>(null);
  const [draft, setDraft] = useState("");
  const [sending, setSending] = useState(false);
  const [botName, setBotName] = useState("");
  const [botJob, setBotJob] = useState("");
  const [botAgent, setBotAgent] = useState<BotAgent>("claude");
  const [botLook, setBotLook] = useState<LookKey>("triangle");
  const [botOwner, setBotOwner] = useState<BotOwner>("person");
  const [makeNotice, setMakeNotice] = useState<string | null>(null);
  const [creating, setCreating] = useState(false);
  const [openingChat, setOpeningChat] = useState(false);
  const [resuming, setResuming] = useState(false);
  const [resumeNotice, setResumeNotice] = useState<string | null>(null);
  const resumingBot = useRef(false);

  const openSession = useCallback(async (row: BotRow, current: () => boolean) => {
    const mine = ++flight.current;
    opening.current = true;
    setOpeningChat(true);
    try {
      const session = await core.openBotSession(row.id);
      if (!current()) return;
      if (!session.id) return;
      const detail = await core.botSession(row.id, session.id);
      if (!current()) return;
      const id = detail.session.id || session.id;
      if (!id) return;
      setSessionId(id);
      setCards(detail.runs);
      setRunNotice(null);
      setSendNotice(null);
    } catch (error) {
      if (!current()) return;
      setSessionId(null);
      setCards([]);
      setRunNotice(botsErrorLine(statusOf(error), error, row.pausedReason));
    } finally {
      if (flight.current === mine) {
        opening.current = false;
        setOpeningChat(false);
      }
    }
  }, [core]);

  const show = useCallback((row: Marked | undefined, current: () => boolean) => {
    if (!row) {
      page.current = null;
      setView({ kind: "list", failed: false });
      return;
    }
    page.current = row.id;
    setView({ kind: "chat", id: row.id, composer: true });
    setSessionId(null);
    setCards([]);
    setRunNotice(null);
    setSendNotice(null);
    setResumeNotice(null);
    setDraft("");
    void openSession(row, current);
  }, [openSession]);

  const load = useCallback(async (current: () => boolean, prefer?: string, keep?: BotView) => {
    flight.current += 1;
    opening.current = false;
    const answer = await core.me().then((me) => ({ me }), () => null);
    if (!current()) return;
    if (!answer || !answer.me || !botsOn(answer.me)) {
      setView({ kind: "off" });
      setRoster([]);
      if (answer) page.current = null;
      return;
    }
    const listed = await core.bots().catch((error: unknown) => ({ error }));
    if ("error" in listed) {
      if (!current()) return;
      setRoster([]);
      page.current = null;
      setListNotice(botsErrorLine(statusOf(listed.error), listed.error));
      setView({ kind: "list", failed: true });
      return;
    }
    if (!current()) return;
    const rows = botRows(listed);
    if (rows.length === 0) {
      setRoster([]);
      page.current = null;
      setListNotice(null);
      setView({ kind: "list", failed: false });
      return;
    }
    const fetched: Listed[] = await Promise.all(rows.map(async (row) => {
      try {
        const runs = await core.botRuns(row.id);
        return { ...row, mark: rowMark(runs), routeMissing: false };
      } catch (error) {
        return { ...row, mark: null, routeMissing: botRouteMissing(statusOf(error)) };
      }
    }));
    if (!current()) return;
    const routeGone = fetched.some((row) => row.routeMissing);
    setRoster(fetched);
    if (routeGone) {
      setListNotice(botsUnavailable());
      page.current = null;
      setView({ kind: "list", failed: false });
      return;
    }
    setListNotice(null);
    const picked = fetched.find((row) => row.id === (prefer ?? page.current));
    if (keep?.kind === "profile" && fetched.some((row) => row.id === keep.id)) {
      setView(keep);
      return;
    }
    show(picked, current);
  }, [core, show]);

  useFocusEffect(useCallback(() => {
    const visit = ++gen.current;
    let live = true;
    void load(() => live && gen.current === visit, undefined, viewRef.current);
    return () => { live = false; };
  }, [load]));

  const choose = (row: Marked) => {
    if (row.id === openId && (sessionId || opening.current)) return;
    haptic("tap");
    const visit = ++gen.current;
    show(row, () => gen.current === visit);
  };

  const submit = async () => {
    const text = draft.trim();
    const row = roster.find((item) => item.id === openId);
    if (!text || posting.current || !row || !sessionId) return;
    const visit = gen.current;
    const sid = sessionId;
    posting.current = true;
    setSending(true);
    setSendNotice(null);
    try {
      const returned = await core.sendBotSessionMessage(row.id, sid, text);
      if (gen.current !== visit) return;
      if (!returned) return;
      setCards([returned]);
      setRunNotice(null);
      setRoster((rows) => rows.map((item) => (item.id === row.id ? { ...item, mark: keepMark(item.mark, returned) } : item)));
      setDraft("");
    } catch (error) {
      if (gen.current !== visit) return;
      const status = statusOf(error);
      const line = botsErrorLine(status, error, row.pausedReason);
      const missing = botRouteMissing(status);
      setCards((shown) => (missing ? [] : shown));
      setSendNotice(missing ? null : line);
      if (missing) setRunNotice(line);
    } finally {
      posting.current = false;
      setSending(false);
    }
  };

  const create = async () => {
    const asked = newBotRequest({ name: botName, job: botJob, agent: botAgent, owner: botOwner, look: botLook });
    if (!asked.ok) {
      setMakeNotice(asked.line);
      return;
    }
    if (creatingBot.current) return;
    const visit = ++gen.current;
    creatingBot.current = true;
    setCreating(true);
    setMakeNotice(null);
    try {
      const created = await core.createBot(asked.body);
      if (gen.current !== visit) return;
      if (!created) {
        setMakeNotice("The bot was not created.");
        return;
      }
      setBotName("");
      setBotJob("");
      setBotAgent("claude");
      setBotLook("triangle");
      setBotOwner("person");
      setView({ kind: "list", failed: false });
      await load(() => gen.current === visit, created.id);
    } catch (error) {
      if (gen.current !== visit) return;
      setMakeNotice(botsErrorLine(statusOf(error), error));
    } finally {
      creatingBot.current = false;
      setCreating(false);
    }
  };

  const viewRef = useRef<BotView>(view);
  viewRef.current = view;
  const profile = view.kind === "profile";
  const openId = view.kind === "chat" || view.kind === "profile" ? view.id : null;
  const openRow = roster.find((row) => row.id === openId) ?? null;
  const making = view.kind === "new";
  const chat = view.kind === "chat" && !!openRow;
  const profileShown = profile && !!openRow;
  const showBox = view.kind === "chat" && view.composer && chat;
  const listShown = view.kind === "list" && !chat;
  const listFailed = view.kind === "list" && view.failed;

  // The run words depend on the clock ("Not started" after 2 minutes). Tick it outside render.
  useEffect(() => {
    const timer = setInterval(() => setNow(Date.now()), 30_000);
    return () => clearInterval(timer);
  }, []);
  const pausedOpen = !!openRow?.paused;
  const canResume = pausedOpen && pauseByHand(openRow?.pausedReason);

  /** Resume the open bot, then read the list again so the input and the row follow Gateway's answer. */
  const resume = async () => {
    const row = openRow;
    if (!row || resumingBot.current) return;
    const visit = gen.current;
    resumingBot.current = true;
    setResuming(true);
    setResumeNotice(null);
    try {
      const answered = await core.resumeBot(row.id);
      if (gen.current !== visit) return;
      if (answered?.paused) {
        setResumeNotice(botPausedLine(answered.pausedReason));
        return;
      }
      setSendNotice(null);
      await load(() => gen.current === visit, row.id);
    } catch (error) {
      if (gen.current !== visit) return;
      setResumeNotice(botsErrorLine(statusOf(error), error, row.pausedReason));
    } finally {
      resumingBot.current = false;
      setResuming(false);
    }
  };
  /**
   * A suggestion asked the bot something: open its chat with the request written in the message box, not sent, so the
   * person finishes it and sends it. A chat already open for this bot keeps its session.
   */
  const askBot = (row: Marked, draft: string) => {
    const opened = page.current === row.id && !!sessionId;
    if (!opened) {
      const visit = ++gen.current;
      show(row, () => gen.current === visit);
    }
    setView({ kind: "chat", id: row.id, composer: true });
    setDraft(draft);
  };
  const openProfile = (row: Marked, from: "chat" | "list") => {
    haptic("tap");
    setView({ kind: "profile", id: row.id, from });
  };
  /** Pause or Resume answered on the profile: take Gateway's bot into the list, so the profile and the rows follow it. */
  const profileChanged = (bot: BotDetail | null) => {
    const apply = (rows: Marked[]) => rows.map((item) => (bot && item.id === bot.id ? { ...item, ...bot, pausedAt: undefined, resumesAt: undefined } : item));
    setRoster(apply);
    setResumeNotice(null);
    if (!bot) {
      const visit = ++gen.current;
      void load(() => gen.current === visit, undefined, viewRef.current);
    }
  };
  /** The bot is deleted: back to the list, without it, then read the list again. */
  const profileDeleted = () => {
    const id = openId;
    page.current = null;
    setRoster((rows) => rows.filter((item) => item.id !== id));
    setView({ kind: "list", failed: false });
    setCards([]);
    const visit = ++gen.current;
    void load(() => gen.current === visit);
  };
  const canSend = draft.trim() !== "" && !sending && !!sessionId && !pausedOpen;
  const retryList = () => {
    haptic("tap");
    const visit = ++gen.current;
    setView({ kind: "loading" });
    void load(() => gen.current === visit);
  };
  const canCreate = newBotRequest({ name: botName, job: botJob, agent: botAgent, owner: botOwner, look: botLook }).ok && !creating;
  const close = () => {
    haptic("tap");
    const step = closeStep(view);
    if (step === "new") {
      setView({ kind: "list", failed: false });
      setMakeNotice(null);
      return;
    }
    if (step === "profile" && view.kind === "profile") {
      setView(view.from === "chat" ? { kind: "chat", id: view.id, composer: true } : { kind: "list", failed: false });
      return;
    }
    if (step === "chat") {
      page.current = null;
      setView({ kind: "list", failed: false });
      setCards([]);
      setRunNotice(null);
      setSendNotice(null);
      setResumeNotice(null);
      return;
    }
    router.back();
  };
  const startNew = () => {
    haptic("tap");
    setMakeNotice(null);
    setBotAgent("claude");
    setBotLook(nextLook(roster.map((row) => lookOf(row.avatar, row.id))));
    setView({ kind: "new" });
  };
  const title = making ? "New bot" : profileShown ? "Profile" : openRow?.name || "Bots";
  const oldest = cards.toReversed();

  return (
    <KeyboardAvoidingView behavior="padding" style={[styles.screen, { backgroundColor: theme.screen, paddingTop: insets.top, paddingBottom: Math.max(insets.bottom, 12) }]}>
      <Stack.Screen options={{ title, headerShown: false, statusBarStyle: dark ? "light" : "dark", contentStyle: { backgroundColor: theme.screen } }} />
      {profileShown ? null : (
      <View style={styles.head}>
        <Pressable accessibilityRole="button" accessibilityLabel={chat || making || profileShown ? "Bots" : "Back"} onPress={close} style={styles.iconButton} hitSlop={8}>
          <Icon name="back" size={18} color={theme.foreground} />
        </Pressable>
        {chat && openRow ? (
          <Pressable accessibilityRole="button" accessibilityLabel={openRow.name + ", profile"} onPress={() => openProfile(openRow, "chat")} style={styles.headButton}>
            <Text style={[styles.headTitle, styles.headTitleInline, { color: theme.foreground }]} numberOfLines={1}>{title}</Text>
          </Pressable>
        ) : (
          <Text style={[styles.headTitle, { color: theme.foreground }]} numberOfLines={1}>{listShown ? "" : title}</Text>
        )}
        {listShown ? (
          <Pressable accessibilityRole="button" accessibilityLabel="Make a bot" onPress={startNew} style={styles.iconButton} hitSlop={8}>
            <Icon name="plus" size={18} color={theme.foreground} />
          </Pressable>
        ) : chat && openRow ? (
          <Pressable accessibilityRole="button" accessibilityLabel="Bot profile" onPress={() => openProfile(openRow, "chat")} style={styles.iconButton} hitSlop={8}>
            <Icon name="info" size={18} color={theme.foreground} />
          </Pressable>
        ) : <View style={styles.iconButton} />}
      </View>
      )}
      <ScrollView style={styles.scroll} keyboardShouldPersistTaps="handled" contentContainerStyle={styles.scrollContent}>
        {listNotice && !chat && !making && !profileShown ? (
          <View style={[styles.stateCard, { backgroundColor: theme.card, borderColor: theme.border }]} accessibilityLiveRegion="polite">
            <Text style={[styles.stateTitle, { color: theme.foreground }]}>{listFailed ? "Couldn't load your bots" : "Bots"}</Text>
            <Text style={[styles.stateLine, { color: theme.muted }]}>{listNotice}</Text>
            {listFailed ? (
              <Pressable accessibilityRole="button" accessibilityLabel="Try again" onPress={retryList} style={[styles.secondaryButton, { borderColor: theme.border }]}>
                <Text style={[styles.secondaryText, { color: theme.foreground }]}>Try again</Text>
              </Pressable>
            ) : null}
          </View>
        ) : null}
        {view.kind === "loading" ? (
          <View style={styles.loading} accessibilityLiveRegion="polite" accessibilityLabel="Loading bots">
            <ActivityIndicator color={theme.tertiary} />
            <Text style={[styles.stateLine, { color: theme.tertiary }]}>Loading bots…</Text>
          </View>
        ) : null}
        {making ? (
          <View style={styles.form}>
            <View style={styles.preview}>
              <View style={[styles.previewTile, { backgroundColor: theme.fill }]}>
                <BotMark look={botLook} size={40} color={theme.foreground} />
              </View>
              <Text style={[styles.previewName, { color: botName.trim() ? theme.foreground : theme.tertiary }]} numberOfLines={1}>{botName.trim() || "New bot"}</Text>
            </View>
            <Text style={[styles.label, { color: theme.tertiary }]}>Name</Text>
            <TextInput accessibilityLabel="Name" placeholder="Name it" placeholderTextColor={theme.tertiary} keyboardAppearance={dark ? "dark" : "light"} value={botName} onChangeText={setBotName} editable={!creating} underlineColorAndroid="transparent" style={[styles.field, { backgroundColor: theme.fill, color: theme.foreground }]} />
            <Text style={[styles.label, { color: theme.tertiary }]}>Look</Text>
            <View accessibilityRole="radiogroup" accessibilityLabel="Look" style={styles.looks}>
              {LOOKS.map((look) => {
                const selected = botLook === look;
                return (
                  <Pressable
                    key={look}
                    accessibilityRole="radio"
                    accessibilityLabel={LOOK_LABELS[look]}
                    accessibilityState={{ selected, disabled: creating }}
                    disabled={creating}
                    onPress={() => { haptic("tap"); setBotLook(look); }}
                    style={[styles.look, { borderColor: selected ? theme.foreground : theme.border, borderWidth: selected ? 2 : StyleSheet.hairlineWidth, backgroundColor: selected ? theme.fill : "transparent" }]}
                  >
                    <BotMark look={look} size={22} color={theme.foreground} />
                  </Pressable>
                );
              })}
            </View>
            <Text style={[styles.label, { color: theme.tertiary }]}>Job</Text>
            <TextInput accessibilityLabel="Job" placeholder="Job" placeholderTextColor={theme.tertiary} keyboardAppearance={dark ? "dark" : "light"} value={botJob} onChangeText={setBotJob} editable={!creating} multiline underlineColorAndroid="transparent" style={[styles.field, styles.jobField, { backgroundColor: theme.fill, color: theme.foreground }]} />
            <Text style={[styles.hint, { color: theme.tertiary }]}>Write it like a note to a new teammate. The bot reads this before every run.</Text>
            <Text style={[styles.label, { color: theme.tertiary }]}>Coding agent</Text>
            <View accessibilityRole="radiogroup" accessibilityLabel="Coding agent" style={styles.chips}>
              {BOT_AGENTS.map((agent) => {
                const selected = botAgent === agent.id;
                return (
                  <Pressable key={agent.id} accessibilityRole="radio" accessibilityLabel={agent.label} accessibilityState={{ selected, disabled: creating }} disabled={creating} onPress={() => { haptic("tap"); setBotAgent(agent.id); }} style={[styles.chip, { backgroundColor: selected ? theme.primary : theme.fill }]}>
                    <Text style={[styles.chipText, { color: selected ? theme.onPrimary : theme.foreground }]}>{agent.label}</Text>
                  </Pressable>
                );
              })}
            </View>
            <Text style={[styles.label, { color: theme.tertiary }]}>Owner</Text>
            <View accessibilityRole="radiogroup" accessibilityLabel="Owner" style={styles.chips}>
              {(["person", "company"] as const).map((owner) => {
                const selected = botOwner === owner;
                const label = owner === "company" ? "Company" : "You";
                return (
                  <Pressable key={owner} accessibilityRole="radio" accessibilityLabel={label} accessibilityState={{ selected, disabled: creating }} disabled={creating} onPress={() => { haptic("tap"); setBotOwner(owner); }} style={[styles.chip, { backgroundColor: selected ? theme.primary : theme.fill }]}>
                    <Text style={[styles.chipText, { color: selected ? theme.onPrimary : theme.foreground }]}>{label}</Text>
                  </Pressable>
                );
              })}
            </View>
            {makeNotice ? <Text style={[styles.notice, { color: theme.danger }]} accessibilityLiveRegion="polite">{makeNotice}</Text> : null}
            <Pressable accessibilityRole="button" accessibilityLabel="Create" accessibilityState={{ disabled: !canCreate, busy: creating }} disabled={!canCreate} onPress={() => { haptic("send"); void create(); }} style={[styles.primary, styles.createButton, { backgroundColor: theme.primary }, !canCreate && styles.off]}>
              {creating ? <ActivityIndicator color={theme.onPrimary} /> : <Text style={[styles.primaryText, { color: theme.onPrimary }]}>Create bot</Text>}
            </Pressable>
          </View>
        ) : null}
        {listShown ? (
          <View>
            <Text style={[styles.largeTitle, { color: theme.foreground }]} accessibilityRole="header">Bots</Text>
            <Text style={[styles.subtitle, { color: theme.tertiary }]}>
              {roster.length === 0 ? "Agents that keep working between chats." : roster.length + (roster.length === 1 ? " bot" : " bots")}
            </Text>
            {roster.length === 0 ? (
              <View style={[styles.empty, { backgroundColor: theme.card, borderColor: theme.border }]}>
                <BotMark look="triangle" size={44} color={theme.tertiary} />
                <Text style={[styles.stateTitle, { color: theme.foreground }]}>No bots yet</Text>
                <Text style={[styles.stateLine, { color: theme.muted, textAlign: "center" }]}>Make a bot, give it a job, and message it from here.</Text>
                <Pressable accessibilityRole="button" accessibilityLabel="Make a bot" onPress={startNew} style={[styles.primary, styles.emptyButton, { backgroundColor: theme.primary }]}>
                  <Icon name="plus" size={16} color={theme.onPrimary} />
                  <Text style={[styles.primaryText, { color: theme.onPrimary }]}>Make a bot</Text>
                </Pressable>
              </View>
            ) : (
              <View accessibilityRole="list" accessibilityLabel="Bots" style={[styles.group, { backgroundColor: theme.card, borderColor: theme.border }]}>
                {roster.map((row, index) => (
                  <Pressable
                    key={row.id}
                    accessibilityRole="button"
                    accessibilityLabel={[row.name, row.job, row.paused ? "Paused" : null, row.mark, row.label].filter(Boolean).join(", ")}
                    accessibilityState={{ selected: row.id === openId }}
                    onPress={() => choose(row)}
                    onLongPress={() => openProfile(row, "list")}
                    style={({ pressed }) => [styles.row, pressed && { backgroundColor: theme.rowPressed }]}
                  >
                    <View style={[styles.markTile, { backgroundColor: theme.fill }]}>
                      <BotMark look={lookOf(row.avatar, row.id)} size={20} color={row.paused ? theme.tertiary : theme.foreground} />
                    </View>
                    <View style={[styles.rowBody, index > 0 && { borderTopColor: theme.separator, borderTopWidth: StyleSheet.hairlineWidth }]}>
                      <View style={styles.rowText}>
                        <View style={styles.rowTitleLine}>
                          <Text style={[styles.rowName, { color: theme.foreground }]} numberOfLines={1}>{row.name}</Text>
                          {row.label ? (
                            <View style={[styles.badge, { backgroundColor: theme.fill }]}>
                              <Icon name="org" size={11} color={theme.muted} />
                              <Text style={[styles.badgeText, { color: theme.muted }]}>{row.label}</Text>
                            </View>
                          ) : null}
                        </View>
                        {row.job ? <Text style={[styles.rowJob, { color: theme.muted }]} numberOfLines={1}>{row.job}</Text> : null}
                      </View>
                      {row.paused ? <Text style={[styles.rowState, { color: theme.tertiary }]}>Paused</Text> : null}
                      {row.mark ? (
                        <View style={styles.needsYou}>
                          <View style={[styles.dot, { backgroundColor: theme.needsYou }]} />
                          <Text style={[styles.rowState, { color: theme.foreground }]}>{row.mark}</Text>
                        </View>
                      ) : null}
                      <Icon name="forward" size={14} color={theme.tertiary} />
                    </View>
                  </Pressable>
                ))}
              </View>
            )}
          </View>
        ) : null}
        {profileShown && openRow ? (
          <BotProfile
            row={openRow}
            newestRun={page.current === openRow.id ? (cards[0]?.status ?? null) : null}
            onBack={close}
            onChanged={profileChanged}
            onDeleted={profileDeleted}
            onAsk={(draft) => askBot(openRow, draft)}
          />
        ) : null}
        {chat && openRow ? (
          <View accessibilityLiveRegion="polite">
            {runNotice ? <Text style={[styles.notice, { color: theme.muted }]}>{runNotice}</Text> : null}
            {!runNotice && openingChat && oldest.length === 0 ? <Text style={[styles.notice, { color: theme.muted }]}>Opening the chat…</Text> : null}
            {!runNotice && !openingChat && oldest.length === 0 ? (
              <View style={styles.intro}>
                <BotMark look={lookOf(openRow.avatar, openRow.id)} size={64} color={theme.foreground} />
                <Text style={[styles.introName, { color: theme.foreground }]}>{openRow.name}</Text>
                {openRow.job ? <Text style={[styles.hint, { color: theme.tertiary, textAlign: "center" }]}>{openRow.job}</Text> : null}
                <Text style={[styles.hint, { color: theme.tertiary, textAlign: "center" }]}>Message it, or wait for a trigger. Each message starts a run.</Text>
              </View>
            ) : null}
            {!runNotice && oldest.length > 0 ? oldest.map((card) => {
              const words = said(openRow, card, cards, now);
              return (
                <View key={card.id} style={styles.card}>
                  {card.message ? (
                    <View style={[styles.bubble, { backgroundColor: theme.userBubble }]}>
                      <Text style={[styles.bubbleText, { color: theme.foreground }]}>{card.message}</Text>
                    </View>
                  ) : null}
                  <View style={styles.answer}>
                    <BotMark look={lookOf(openRow.avatar, openRow.id)} size={16} color={theme.foreground} />
                    <View style={styles.answerBody}>
                      {words.word ? <Text style={[styles.facts, { color: theme.tertiary }]}>{words.word}</Text> : null}
                      {words.line ? <Text style={[styles.answerLine, { color: theme.foreground }]}>{words.line}</Text> : null}
                    </View>
                  </View>
                </View>
              );
            }) : null}
          </View>
        ) : null}
      </ScrollView>
      {showBox ? (
        <View style={styles.composer}>
          {pausedOpen ? (
            <>
            <View style={[styles.pausedBar, { backgroundColor: theme.fill }]} accessibilityLiveRegion="polite">
              <Text style={[styles.pausedText, styles.pausedLine, { color: theme.muted }]}>{botPausedLine(openRow?.pausedReason)}</Text>
              {canResume ? (
                <Pressable
                  accessibilityRole="button"
                  accessibilityLabel="Resume"
                  accessibilityState={{ disabled: resuming, busy: resuming }}
                  disabled={resuming}
                  onPress={() => { haptic("tap"); void resume(); }}
                  style={[styles.primary, styles.resumeButton, { backgroundColor: theme.primary }, resuming && styles.off]}
                >
                  {resuming ? <ActivityIndicator color={theme.onPrimary} /> : <Text style={[styles.primaryText, { color: theme.onPrimary }]}>Resume</Text>}
                </Pressable>
              ) : null}
            </View>
            {resumeNotice ? (
              <View style={[styles.sendError, { backgroundColor: theme.dangerFaint }]} accessibilityLiveRegion="polite">
                <Text style={[styles.pausedText, { color: theme.danger }]}>{resumeNotice}</Text>
              </View>
            ) : null}
            </>
          ) : null}
          {sendNotice ? (
            <View style={[styles.sendError, { backgroundColor: theme.dangerFaint }]} accessibilityLiveRegion="polite">
              <Text style={[styles.pausedText, { color: theme.danger }]}>{sendNotice}</Text>
            </View>
          ) : null}
          <View style={styles.composerRow}>
            <TextInput
              accessibilityLabel="Message the bot"
              placeholder={pausedOpen ? "This bot is paused" : "Message the bot"}
              placeholderTextColor={theme.tertiary}
              keyboardAppearance={dark ? "dark" : "light"}
              value={draft}
              onChangeText={setDraft}
              editable={!sending && !pausedOpen}
              multiline
              underlineColorAndroid="transparent"
              style={[styles.field, styles.message, { backgroundColor: theme.fill, color: theme.foreground }]}
            />
            <Pressable accessibilityRole="button" accessibilityLabel="Send" accessibilityState={{ disabled: !canSend, busy: sending }} disabled={!canSend} onPress={() => { haptic("send"); void submit(); }} style={[styles.primary, { backgroundColor: theme.primary }, !canSend && styles.off]}>
              <Text style={[styles.primaryText, { color: theme.onPrimary }]}>Send</Text>
            </Pressable>
          </View>
        </View>
      ) : null}
    </KeyboardAvoidingView>
  );
}

const styles = StyleSheet.create({
  screen: { flex: 1 },
  head: { height: 44, flexDirection: "row", alignItems: "center", paddingHorizontal: 8, gap: 4 },
  iconButton: { width: 44, height: 44, alignItems: "center", justifyContent: "center" },
  headTitle: { flex: 1, fontFamily: font.medium, fontSize: 17, lineHeight: 22 },
  headButton: { flex: 1, height: 44, justifyContent: "center" },
  headTitleInline: { flex: 0 },
  scroll: { flex: 1 },
  scrollContent: { flexGrow: 1, paddingHorizontal: 16, paddingBottom: 16 },
  row: { flexDirection: "row", alignItems: "center", gap: 12 },
  rowName: { flexShrink: 1, fontFamily: font.medium, ...text.base },
  quiet: { flex: 1, fontFamily: font.regular, ...text.secondary },
  dot: { width: 8, height: 8, borderRadius: 4 },
  looks: { flexDirection: "row", flexWrap: "wrap", gap: 6 },
  look: { width: 48, height: 48, borderRadius: 12, alignItems: "center", justifyContent: "center" },
  notice: { fontFamily: font.regular, ...text.secondary, paddingHorizontal: 8, paddingVertical: 8 },
  intro: { alignItems: "center", paddingTop: 72, gap: 8, paddingHorizontal: 24 },
  introName: { fontFamily: font.medium, ...text.body },
  hint: { fontFamily: font.regular, ...text.caption },
  card: { gap: 10, marginBottom: 18 },
  bubble: { alignSelf: "flex-end", maxWidth: "75%", borderRadius: 12, paddingHorizontal: 12, paddingVertical: 8 },
  bubbleText: { fontFamily: font.regular, fontSize: 15, lineHeight: 20 },
  answer: { flexDirection: "row", alignItems: "flex-start", gap: 10 },
  answerBody: { flex: 1, gap: 4 },
  facts: { fontFamily: font.regular, fontSize: 12, lineHeight: 16 },
  answerLine: { fontFamily: font.regular, fontSize: 15, lineHeight: 20 },
  composer: { paddingHorizontal: 16, paddingTop: 8, gap: 6 },
  composerRow: { flexDirection: "row", alignItems: "flex-end", gap: 8 },
  form: { gap: 8, paddingTop: 4, paddingBottom: 16 },
  preview: { alignItems: "center", gap: 10, paddingVertical: 12 },
  previewTile: { width: 72, height: 72, borderRadius: 20, alignItems: "center", justifyContent: "center" },
  previewName: { fontFamily: font.medium, ...text.lg },
  label: { fontFamily: font.medium, fontSize: 13, lineHeight: 18, marginTop: 10, paddingHorizontal: 4 },
  field: { minHeight: 44, borderRadius: 10, fontFamily: font.regular, fontSize: 16, lineHeight: 21, paddingHorizontal: 14, paddingVertical: 11 },
  jobField: { minHeight: 96, textAlignVertical: "top" },
  message: { flex: 1, maxHeight: 120, textAlignVertical: "top" },
  chips: { flexDirection: "row", flexWrap: "wrap", gap: 6 },
  chip: { minHeight: 38, borderRadius: 10, paddingHorizontal: 14, alignItems: "center", justifyContent: "center" },
  chipText: { fontFamily: font.medium, fontSize: 13, lineHeight: 18 },
  primary: { minHeight: 36, borderRadius: 8, paddingHorizontal: 14, alignItems: "center", justifyContent: "center" },
  primaryText: { fontFamily: font.medium, fontSize: 15, lineHeight: 20 },
  off: { opacity: 0.4 },
  createButton: { minHeight: 48, borderRadius: 12, marginTop: 16 },
  largeTitle: { fontFamily: font.display, ...text.xxl, letterSpacing: -0.4, paddingHorizontal: 4, paddingTop: 8 },
  subtitle: { fontFamily: font.regular, ...text.sm, paddingHorizontal: 4, paddingTop: 2, paddingBottom: 16 },
  group: { borderRadius: 14, borderWidth: StyleSheet.hairlineWidth, overflow: "hidden" },
  markTile: { width: 36, height: 36, borderRadius: 10, alignItems: "center", justifyContent: "center", marginLeft: 12, marginVertical: 10 },
  rowBody: { flex: 1, minHeight: 60, flexDirection: "row", alignItems: "center", gap: 8, paddingRight: 12, paddingVertical: 8 },
  rowText: { flex: 1, gap: 2 },
  rowTitleLine: { flexDirection: "row", alignItems: "center", gap: 6 },
  rowJob: { fontFamily: font.regular, ...text.caption },
  rowState: { fontFamily: font.regular, ...text.caption },
  badge: { flexDirection: "row", alignItems: "center", gap: 3, borderRadius: 6, paddingHorizontal: 6, paddingVertical: 1 },
  badgeText: { fontFamily: font.medium, fontSize: 11, lineHeight: 15 },
  needsYou: { flexDirection: "row", alignItems: "center", gap: 5 },
  empty: { alignItems: "center", gap: 8, borderRadius: 14, borderWidth: StyleSheet.hairlineWidth, paddingVertical: 32, paddingHorizontal: 24 },
  emptyButton: { flexDirection: "row", gap: 6, marginTop: 8, paddingHorizontal: 16, minHeight: 40 },
  loading: { alignItems: "center", gap: 10, paddingTop: 96 },
  stateCard: { gap: 6, borderRadius: 14, borderWidth: StyleSheet.hairlineWidth, padding: 16, marginTop: 12, marginBottom: 8 },
  stateTitle: { fontFamily: font.medium, ...text.base },
  stateLine: { fontFamily: font.regular, ...text.sm },
  secondaryButton: { alignSelf: "flex-start", marginTop: 6, minHeight: 36, borderRadius: 8, borderWidth: StyleSheet.hairlineWidth, paddingHorizontal: 14, alignItems: "center", justifyContent: "center" },
  secondaryText: { fontFamily: font.medium, fontSize: 14, lineHeight: 19 },
  pausedBar: { flexDirection: "row", alignItems: "center", gap: 12, borderRadius: 12, paddingLeft: 12, paddingRight: 6, paddingVertical: 6, minHeight: 48 },
  pausedLine: { flex: 1 },
  resumeButton: { minHeight: 36, minWidth: 84, borderRadius: 9 },
  sendError: { borderRadius: 10, paddingHorizontal: 12, paddingVertical: 8 },
  pausedText: { fontFamily: font.regular, ...text.sm },
});
