import { runSessionOf, type Bot, type BotTrigger, type RunCard } from "@nexus/kit";
import { Stack, useFocusEffect, useLocalSearchParams } from "expo-router";
import { useCallback, useState } from "react";
import { HISTORY_STATUS, historyDetail, outcome } from "@/bot-history";
import { Empty, Footnote, Loading, Page, Row, Section } from "@/list";
import { AdminHead } from "@/people-controls";
import { useToast } from "@/toast";
import { useBotsClient } from "@/use-bots";

/** Runs per page, as the desktop's History. */
const PAGE = 20;

const message = (error: unknown) => (error instanceof Error ? error.message : String(error));

/**
 * One bot's runs, newest first, as the desktop's History tab: how each ended, when, what woke it, how long it took and
 * what it cost. A run that started opens its session, with every step.
 */
export default function BotHistory() {
  const { id } = useLocalSearchParams<{ id: string }>();
  const bots = useBotsClient();
  const toast = useToast();
  const [bot, setBot] = useState<Bot>();
  const [triggers, setTriggers] = useState<BotTrigger[]>();
  const [runs, setRuns] = useState<RunCard[]>();
  const [before, setBefore] = useState<string>();
  const [error, setError] = useState<string>();

  const load = useCallback(() => {
    bots.bot(id).then(setBot, () => undefined);
    bots.triggers(id).then(setTriggers, () => setTriggers([]));
    bots.runs(id, { limit: PAGE }).then(
      (page) => { setRuns(page.runs); setBefore(page.nextBefore); setError(undefined); },
      (e: unknown) => setError(message(e)),
    );
  }, [bots, id]);
  useFocusEffect(load);

  const more = () => {
    if (!before) return;
    bots.runs(id, { limit: PAGE, before }).then((page) => {
      setRuns((now) => [...(now ?? []), ...page.runs.filter((run) => !now?.some((one) => one.id === run.id))]);
      setBefore(page.nextBefore);
    }, (e: unknown) => toast({ text: message(e) }));
  };

  const name = bot?.name ?? "This bot";
  const now = Date.now();

  return (
    <Page onRefresh={load}>
      <Stack.Screen options={{ title: "History" }} />
      <AdminHead title="History" purpose={`Each time ${name} woke, newest first.`} />
      {error && !runs ? <Footnote tone="danger">{`The runs did not load: ${error}`}</Footnote> : null}
      {!runs && !error ? <Loading rows={4} /> : null}
      {runs ? (
        <Section>
          {runs.length === 0 ? <Empty>{`No runs yet. ${name} wakes when a trigger fires or a message comes.`}</Empty> : null}
          {runs.map((run) => {
            const session = run.status === "queued" ? undefined : runSessionOf(run);
            const status = HISTORY_STATUS[run.status];
            return (
              <Row
                key={run.id}
                label={outcome(bot ?? { paused: false }, run, runs, now)}
                detail={historyDetail(run, triggers, now)}
                value={status}
                valueTone={run.status === "failed" ? "danger" : undefined}
                href={session ? { pathname: "/cloud-sessions/[id]", params: { id: session } } : undefined}
                accessibilityHint={session ? "Shows every step of this run" : undefined}
              />
            );
          })}
          {before ? <Row label="Show older runs" tone="primary" onPress={more} /> : null}
        </Section>
      ) : null}
    </Page>
  );
}
