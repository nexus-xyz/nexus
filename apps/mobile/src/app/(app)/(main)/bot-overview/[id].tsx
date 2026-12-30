import { BOT_NAME_MAX, triggerRequest, type Bot, type BotTrigger, type RunCard } from "@nexus/kit";
import { router, Stack, useFocusEffect, useLocalSearchParams } from "expo-router";
import { useCallback, useState } from "react";
import { Alert } from "react-native";
import { useAuth } from "@/auth";
import { Switch } from "@/controls";
import { botActions, botStatus, deleteText, newName, resumeBlocked, statusWord } from "@/bot-rules";
import { outcome, when } from "@/bot-history";
import { triggerTitle } from "@/bot-triggers";
import { botChatHref } from "@/bots-drawer";
import { Footnote, Loading, Page, Row, Section } from "@/list";
import { AdminHead, Fact, FootAction, SheetField, SheetForm } from "@/people-controls";
import { Sheet } from "@/sheet";
import { useToast } from "@/toast";
import { TriggerSheet } from "@/trigger-sheet";
import { useBotsClient, useOrgAdmin } from "@/use-bots";

/** The newest runs the page reads: enough for the bot's state and its History row. */
const RECENT = 5;

const message = (error: unknown) => (error instanceof Error ? error.message : String(error));

/**
 * One bot's page, as the desktop's bot overview: its chat, History and Memory first, then its state, Pause or Resume,
 * and its triggers (each one switches on and off). Rename and Delete are for a bot the person may change; Nexus is
 * never renamed or deleted (`bot-rules.ts`).
 */
export default function BotOverview() {
  const { id } = useLocalSearchParams<{ id: string }>();
  const bots = useBotsClient();
  const admin = useOrgAdmin();
  const { orgName } = useAuth();
  const toast = useToast();
  const [bot, setBot] = useState<Bot>();
  const [triggers, setTriggers] = useState<BotTrigger[]>();
  const [runs, setRuns] = useState<RunCard[]>();
  const [error, setError] = useState<string>();
  const [busy, setBusy] = useState(false);
  const [renaming, setRenaming] = useState(false);
  const [adding, setAdding] = useState(false);

  const load = useCallback(() => {
    bots.bot(id).then((read) => { setBot(read); setError(undefined); }, (e: unknown) => setError(message(e)));
    bots.triggers(id).then(setTriggers, () => setTriggers([]));
    bots.runs(id, { limit: RECENT }).then((page) => setRuns(page.runs), () => setRuns([]));
  }, [bots, id]);
  useFocusEffect(load);

  const act = (work: () => Promise<Bot | void>, done?: string) => {
    setBusy(true);
    work()
      .then((read) => {
        if (read) setBot(read);
        if (done) toast({ text: done });
      })
      .catch((e: unknown) => toast({ text: message(e) }))
      .finally(() => setBusy(false));
  };

  const toggle = (trigger: BotTrigger, enabled: boolean) => {
    const body = triggerRequest(trigger, { enabled });
    if (!body) return toast({ text: "This trigger can only be changed on the desktop." });
    setTriggers((now) => now?.map((one) => (one.id === trigger.id ? { ...one, enabled } : one)));
    bots.saveTrigger(id, trigger.id, body).catch((e: unknown) => {
      setTriggers((now) => now?.map((one) => (one.id === trigger.id ? { ...one, enabled: !enabled } : one)));
      toast({ text: message(e) });
    });
  };

  const removeTrigger = (trigger: BotTrigger) =>
    Alert.alert("Delete this trigger?", `${triggerTitle(trigger)} no longer wakes the bot.`, [
      { text: "Cancel", style: "cancel" },
      {
        text: "Delete",
        style: "destructive",
        onPress: () => bots.removeTrigger(id, trigger.id).then(load, (e: unknown) => toast({ text: message(e) })),
      },
    ]);

  const remove = (target: Bot) =>
    Alert.alert(`Delete ${target.name}?`, deleteText(target, runs?.[0]?.status, orgName ?? undefined), [
      { text: "Cancel", style: "cancel" },
      {
        text: "Delete",
        style: "destructive",
        onPress: () =>
          bots.remove(target.id).then(
            () => {
              toast({ text: `Deleted ${target.name}` });
              router.replace("/bots");
            },
            (e: unknown) => toast({ text: message(e) }),
          ),
      },
    ]);

  if (!bot) {
    return (
      <Page>
        <Stack.Screen options={{ title: "Bot" }} />
        {error ? <Footnote tone="danger">{error}</Footnote> : <Loading />}
      </Page>
    );
  }

  const actions = botActions(bot, admin);
  const blocked = bot.paused ? resumeBlocked(bot.pausedReason) : undefined;
  const now = Date.now();
  const status = statusWord(botStatus(bot, runs, now)) ?? "Ready";
  const newest = runs?.[0];

  return (
    <Page onRefresh={load}>
      <Stack.Screen options={{ title: bot.name }} />
      <AdminHead title={bot.name} purpose={bot.job} />
      <Section>
        <Row label={`Message ${bot.name}`} icon="comment" href={botChatHref(bot.id)} />
        <Row
          label="History"
          detail={newest ? `${when(newest.startedAt ?? newest.queuedAt, now)} · ${outcome(bot, newest, runs ?? [], now)}` : runs ? "No runs yet" : undefined}
          icon="history"
          href={{ pathname: "/bot-history/[id]", params: { id: bot.id } }}
        />
        <Row label="Memory" detail="What it remembers between runs" icon="brain" href={{ pathname: "/bot-memory/[id]", params: { id: bot.id } }} />
      </Section>
      <Section footer={blocked}>
        <Fact label="State" value={status} />
        <Fact label="Owner" value={bot.ownerKind === "company" ? "Company" : "You"} />
        <Fact label="Runs on" value={bot.runsOn === "byoc" ? "A computer" : "The cloud"} />
        {actions.includes("pause") ? <Row label="Pause" disabled={busy} onPress={() => act(() => bots.pause(bot.id), `Paused ${bot.name}`)} /> : null}
        {actions.includes("resume") ? <Row label="Resume" disabled={busy || !!blocked} onPress={() => act(() => bots.resume(bot.id), `Resumed ${bot.name}`)} /> : null}
        {actions.includes("rename") ? <Row label="Rename" disabled={busy} onPress={() => setRenaming(true)} /> : null}
      </Section>

      <Section title="Triggers" footer={triggers?.length ? undefined : "Without a trigger, the bot runs when you message it."}>
        {!triggers ? <Loading rows={1} bare /> : null}
        {triggers?.map((trigger) => (
          <Row
            key={trigger.id}
            label={triggerTitle(trigger)}
            detail={trigger.prompt}
            onLongPress={actions.length ? () => removeTrigger(trigger) : undefined}
            accessibilityHint={actions.length ? "Long press to delete" : undefined}
            accessory={<Switch value={trigger.enabled} disabled={!actions.length} onValueChange={(on) => toggle(trigger, on)} accessibilityLabel={`${triggerTitle(trigger)} on`} />}
          />
        ))}
        {actions.length ? <Row label="Add a trigger" icon="plus" tone="primary" onPress={() => setAdding(true)} /> : null}
      </Section>

      {actions.includes("delete") ? <FootAction label={`Delete ${bot.name}`} tone="danger" onPress={() => remove(bot)} disabled={busy} /> : null}

      <RenameSheet
        bot={bot}
        visible={renaming}
        onClose={() => setRenaming(false)}
        onSave={(name) => bots.update(bot.id, { name }).then((read) => { setBot(read); toast({ text: `Renamed to ${read.name}` }); })}
      />
      <TriggerSheet botId={bot.id} visible={adding} onClose={() => setAdding(false)} onAdded={load} />
    </Page>
  );
}

function RenameSheet({ bot, visible, onClose, onSave }: { bot: Bot; visible: boolean; onClose: () => void; onSave: (name: string) => Promise<void> }) {
  const [text, setText] = useState(bot.name);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const name = newName(text, bot.name);
  return (
    <Sheet visible={visible} onClose={onClose}>
      <SheetForm
        title={`Rename ${bot.name}`}
        action="Save"
        disabled={!name}
        busy={busy}
        error={error}
        onSubmit={() => {
          if (!name) return;
          setBusy(true);
          setError(null);
          onSave(name)
            .then(onClose, (e: unknown) => setError(message(e)))
            .finally(() => setBusy(false));
        }}
      >
        <SheetField value={text} onChangeText={setText} maxLength={BOT_NAME_MAX} placeholder="Name" accessibilityLabel="Bot name" autoFocus />
      </SheetForm>
    </Sheet>
  );
}
