import type { Bot } from "@nexus/kit";
import { router, useFocusEffect, useLocalSearchParams } from "expo-router";
import { useCallback, useEffect, useState } from "react";
import { botStatus, statusWord } from "@/bot-rules";
import { botChatHref } from "@/bots-drawer";
import { Empty, Footnote, Initial, Loading, Page, Row, Section } from "@/list";
import { NewBotSheet } from "@/new-bot-sheet";
import { AdminHead } from "@/people-controls";
import { useBots, useOrgAdmin } from "@/use-bots";

/**
 * All bots: Nexus, then the person's own, then the company's, each with what it is doing. A row opens the bot's page,
 * with its chat, history and memory; the drawer's rows open the chat itself. New bot makes one in a sheet; `?new=1`
 * opens the sheet, as the drawer's "Make a bot" does.
 */
export default function Bots() {
  const params = useLocalSearchParams<{ new?: string }>();
  const [focused, setFocused] = useState(false);
  useFocusEffect(useCallback(() => {
    setFocused(true);
    return () => setFocused(false);
  }, []));
  const bots = useBots(focused, true);
  const admin = useOrgAdmin();
  const [creating, setCreating] = useState(params.new === "1");
  useEffect(() => { if (params.new === "1") setCreating(true); }, [params.new]);
  const now = Date.now();
  const all = [...(bots.nexus ? [bots.nexus] : []), ...bots.others];
  const line = (bot: Bot) => statusWord(botStatus(bot, bots.runs[bot.id], now)) ?? undefined;
  const mine = bots.others.filter((bot) => bot.ownerKind !== "company");
  const company = bots.others.filter((bot) => bot.ownerKind === "company");
  const row = (bot: Bot) => (
    <Row
      key={bot.id}
      leading={<Initial name={bot.name} />}
      label={bot.name}
      detail={bot.job || undefined}
      value={line(bot)}
      valueTone={bot.paused ? "tertiary" : undefined}
      href={{ pathname: "/bot-overview/[id]", params: { id: bot.id } }}
    />
  );

  return (
    <Page onRefresh={bots.refresh} refreshing={bots.loading && all.length > 0}>
      <AdminHead title="Bots" purpose="Agents that work for you in the cloud, on a schedule or when something happens." add={{ label: "New bot", onPress: () => setCreating(true) }} />
      {bots.error && !all.length ? <Footnote tone="danger">{bots.error}</Footnote> : null}
      {bots.loading && !all.length && !bots.error ? <Loading /> : null}
      {bots.nexus ? <Section>{row(bots.nexus)}</Section> : null}
      {mine.length ? <Section title="Yours">{mine.map(row)}</Section> : null}
      {company.length ? <Section title="Company">{company.map(row)}</Section> : null}
      {!bots.loading && !bots.error && !bots.others.length ? (
        <Section>
          <Empty>No bots yet. Make one with +.</Empty>
        </Section>
      ) : null}
      <NewBotSheet
        visible={creating}
        onClose={() => setCreating(false)}
        admin={admin}
        agent={bots.nexus?.agent}
        onCreated={(bot) => {
          bots.refresh();
          router.push(botChatHref(bot.id));
        }}
      />
    </Page>
  );
}
