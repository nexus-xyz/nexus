import { NEXUS_BOT, runLive, type Bot, type BotSession, type RunCard } from "@nexus/kit";
import { useCallback, useEffect, useRef, useState } from "react";
import { AppState } from "react-native";
import { useStored } from "@/auth";
import { botMessage } from "@/bot-rules";
import { useBotsClient } from "@/use-bots";

/** How long the chat waits before it reads a live conversation again, and after a read that failed. */
const FOLLOW_MS = 3_000;
const RETRY_MS = 15_000;

const message = (error: unknown) => (error instanceof Error ? error.message : String(error));

/**
 * One chat with a bot, as the desktop's (`crates/nexus-desktop-models/src/bots_chat.rs`): its conversation and the
 * run cards in it, newest first. A bot other than Nexus has one conversation, which opening asks Gateway for (it makes
 * it on first use). Nexus has many: the chat opens the one kept from last time, or `pick`'s, or none until the first
 * message makes one. A message answers its run's card at once; while a card is queued or running the chat reads the
 * conversation again every few seconds. A read that fails keeps the cards on screen and is tried again later.
 */
export function useBotChat(botId: string) {
  const bots = useBotsClient();
  const nexus = botId === NEXUS_BOT;
  const kept = useStored<string>("cache", `bot-conversation:${botId}`);
  const [bot, setBot] = useState<Bot>();
  const [session, setSession] = useState<BotSession | undefined>();
  const [cards, setCards] = useState<RunCard[]>([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string>();
  const [sending, setSending] = useState(false);
  const [sendError, setSendError] = useState<string>();
  const alive = useRef(true);
  useEffect(() => () => { alive.current = false; }, []);

  const loadBot = useCallback(() => {
    bots.bot(botId).then((read) => { if (alive.current) setBot(read); }, (e: unknown) => { if (alive.current) setError(message(e)); });
  }, [bots, botId]);

  /** Read `id` with its cards. Keeps what is on screen when the read fails. */
  const read = useCallback(async (id: string) => {
    try {
      const detail = await bots.session(botId, id);
      if (!alive.current) return false;
      setSession((now) => (detail.session.id ? detail.session : now));
      setCards(detail.runs);
      setError(undefined);
      return true;
    } catch (e) {
      if (alive.current) setError(message(e));
      return false;
    }
  }, [bots, botId]);

  /** Open `id`, or the bot's one conversation, or (for Nexus) the kept one; a new Nexus conversation waits for a message. */
  const open = useCallback(async (id?: string) => {
    setLoading(true);
    setCards([]);
    setError(undefined);
    try {
      const target = id ?? (nexus ? kept.load() : (await bots.openSession(botId)).id);
      if (!alive.current) return;
      if (!target) return setSession(undefined);
      setSession({ id: target, botId });
      if (nexus) kept.save(target);
      const ok = await read(target);
      // A kept Nexus conversation that is gone starts over.
      if (!ok && nexus && !id) {
        kept.remove();
        setSession(undefined);
        setError(undefined);
      }
    } catch (e) {
      if (alive.current) setError(message(e));
    } finally {
      if (alive.current) setLoading(false);
    }
  }, [bots, botId, nexus, kept, read]);

  useEffect(() => {
    loadBot();
    void open();
  }, [loadBot, open]);

  // Follow a live card while the app is in front.
  const live = cards.some((card) => runLive(card.status));
  const sessionId = session?.id;
  useEffect(() => {
    if (!live || !sessionId) return;
    let timer: ReturnType<typeof setTimeout>;
    let stopped = false;
    const tick = async () => {
      const ok = AppState.currentState !== "active" || (await read(sessionId));
      if (!stopped) timer = setTimeout(() => void tick(), ok ? FOLLOW_MS : RETRY_MS);
      if (ok) loadBot();
    };
    timer = setTimeout(() => void tick(), FOLLOW_MS);
    return () => { stopped = true; clearTimeout(timer); };
  }, [live, sessionId, read, loadBot]);

  /** Send `text`. Resolves true when Gateway took it; the box keeps the text otherwise. */
  const send = useCallback(async (text: string): Promise<boolean> => {
    const checked = botMessage(text);
    if ("error" in checked) {
      setSendError(checked.error);
      return false;
    }
    setSending(true);
    setSendError(undefined);
    try {
      let target = session?.id;
      if (!target) {
        const made = await bots.openSession(botId);
        target = made.id;
        if (nexus) kept.save(target);
        if (alive.current) setSession(made);
      }
      const card = await bots.send(botId, target, checked.text);
      if (alive.current) setCards((now) => [card, ...now.filter((one) => one.id !== card.id)]);
      return true;
    } catch (e) {
      if (alive.current) setSendError(message(e));
      return false;
    } finally {
      if (alive.current) setSending(false);
    }
  }, [bots, botId, nexus, kept, session?.id]);

  /** Take back a queued message before it starts. */
  const cancel = useCallback(async (run: string) => {
    try {
      await bots.cancelRun(botId, run);
      if (session?.id) await read(session.id);
    } catch (e) {
      if (alive.current) setSendError(message(e));
    }
  }, [bots, botId, read, session?.id]);

  /** Nexus only: a new conversation, made when its first message is sent. */
  const startOver = useCallback(() => {
    kept.remove();
    setSession(undefined);
    setCards([]);
    setError(undefined);
    setSendError(undefined);
  }, [kept]);

  return {
    nexus, bot, session, cards, loading, error, sending, sendError, live,
    send, cancel, open, startOver, refresh: () => { loadBot(); if (session?.id) void read(session.id); },
    clearSendError: () => setSendError(undefined),
  };
}

/** Nexus's conversations, newest first, for the picker. */
export function useBotConversations(botId: string, visible: boolean) {
  const bots = useBotsClient();
  const [sessions, setSessions] = useState<BotSession[]>();
  const [error, setError] = useState<string>();
  useEffect(() => {
    if (!visible) return;
    let active = true;
    bots.sessions(botId).then((read) => { if (active) { setSessions(read); setError(undefined); } }, (e: unknown) => { if (active) setError(message(e)); });
    return () => { active = false; };
  }, [bots, botId, visible]);
  return { sessions, error };
}
