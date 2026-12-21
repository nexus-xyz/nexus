import type { AgentWriteSetting, ChatWriteSetting, Connection, ConnectorAvailability, ConnectorDetail, ConnectorRequest, TeamSummary } from "@nexus/kit";
import { Stack, useLocalSearchParams } from "expo-router";
import { useCallback, useEffect, useState } from "react";
import { ConnectorMark } from "@/connector-mark";
import { connectorLabel } from "@/activity";
import { useAuth, useCore } from "@/auth";
import { Fact } from "@/fact";
import { haptic } from "@/haptics";
import { askState, canDo, canDoLine, connectionStatus, integrationsOn, whoLine } from "@/integrations";
import { Blank, Empty, Field, Footnote, LargeTitle, Loading, Page, Row, Section } from "@/list";

const day = (iso: string) => new Date(iso).toLocaleDateString("en-GB", { day: "numeric", month: "short", year: "numeric" });

/**
 * One connector, full screen (brand v5's P105·D "An item", from P11·C): what it is for, who may use it and when that
 * last changed, the accounts it runs with, and what it can do, each operation a read or a change. Connecting, signing
 * in again and choosing who may use it are on a computer, which its foot says. The one action here is a member's: one
 * that is off for them asks an admin, with an optional note, for the whole organization (P11·B).
 * With `EXPO_PUBLIC_NEXUS_INTEGRATIONS=on` (Assistant board A6), it also says what Nexus can do with your
 * accounts there, in Nexus UI's words.
 */
const A6 = integrationsOn(process.env.EXPO_PUBLIC_NEXUS_INTEGRATIONS);

export default function Integration() {
  const { name } = useLocalSearchParams<{ name: string }>();
  const core = useCore();
  const { orgName } = useAuth();
  const [connector, setConnector] = useState<ConnectorDetail | null>(null);
  const [availability, setAvailability] = useState<ConnectorAvailability | undefined>();
  const [connections, setConnections] = useState<Connection[]>([]);
  const [teams, setTeams] = useState<TeamSummary[]>([]);
  const [chat, setChat] = useState<ChatWriteSetting | undefined>();
  const [mine, setMine] = useState<AgentWriteSetting | undefined>();
  const [error, setError] = useState<string | null>(null);
  const [requests, setRequests] = useState<ConnectorRequest[]>([]);
  const [note, setNote] = useState("");
  const [asking, setAsking] = useState(false);
  const [askError, setAskError] = useState<string | null>(null);
  const load = useCallback(() => {
    core.describeConnector(name).then(
      (c) => {
        setConnector(c);
        setError(null);
      },
      (e: Error) => setError(e.message),
    );
    core.connectorAvailability().then((r) => setAvailability(r.connectors.find((c) => c.name === name)), () => undefined);
    core.connections().then((r) => setConnections(r.connections.filter((c) => c.connector === name)), () => undefined);
    core.teams().then((r) => setTeams(r.teams), () => undefined);
    core.connectorRequests({ mine: true, state: "held" }).then((r) => setRequests(r.requests), () => setRequests([]));
    if (A6) {
      core.chatWrites().then(setChat, () => setChat(undefined));
      core.agentWrites().then(setMine, () => setMine(undefined));
    }
  }, [core, name]);
  useEffect(load, [load]);

  const ask = async () => {
    setAsking(true);
    setAskError(null);
    try {
      const { request } = await core.requestConnector({ connector: name, ...(note.trim() ? { note: note.trim() } : {}) });
      setRequests((held) => [request, ...held.filter((r) => r.id !== request.id)]);
      setNote("");
      haptic("success");
    } catch (e) {
      haptic("error");
      setAskError(e instanceof Error ? e.message : String(e));
    } finally {
      setAsking(false);
    }
  };

  const title = connector?.displayName || connectorLabel(name);
  if (!connector) return error ? <Blank title={`Couldn't load ${title}`} body={error} tone="danger" /> : <Loading alone />;
  const org = orgName ?? "";
  // One this Gateway does not offer is off for everyone, whatever the organization chose: say only that.
  const offered = connector.offered !== false;
  const who = offered ? whoLine(availability, connector.usable, org, (slug) => teams.find((t) => t.slug === slug)?.name ?? slug) : undefined;
  const choice = offered ? availability : undefined;
  return (
    <Page onRefresh={load}>
      <Stack.Screen options={{ title, headerTitle: "", headerBackButtonDisplayMode: "default" }} />
      <LargeTitle>{title}</LargeTitle>
      <ConnectorMark mark={connector.icon} />
      <Footnote>{[connector.category, connector.purpose || connector.description].filter(Boolean).join(" · ")}</Footnote>
      <Section>
        {who ? <Fact label="Who may use it" value={who} /> : null}
        {A6 && connections.length ? <Fact label="What Nexus can do" value={canDoLine(canDo(name, chat, mine), org)} /> : null}
        {choice?.changedAt ? <Fact label="Changed" value={day(choice.changedAt)} /> : null}
        {choice?.default ? <Fact label="Comes from" value="The connector's default" /> : null}
        {connector.stage === "preview" ? <Fact label="Release" value={offered ? "Preview" : "In preview, not offered here yet"} /> : null}
      </Section>
      {offered ? null : <Footnote>{`This Gateway does not offer ${title} yet. Its accounts are kept, and no call uses them.`}</Footnote>}
      {!availability && askState(connector, requests) === "Ask" ? (
        <Section title={`Ask to use ${title}`} footer={askError ?? `For all of ${org || "the organization"}. Owners and admins decide, and you'll hear in Nexus.`} footerTone={askError ? "danger" : undefined}>
          <Field value={note} onChangeText={setNote} placeholder="Why (optional)" maxLength={500} multiline accessibilityLabel="Why you need it" />
          <Row label={asking ? "Sending…" : "Send request"} onPress={asking ? undefined : () => void ask()} accessibilityRole="button" />
        </Section>
      ) : null}
      {!availability && askState(connector, requests) === "Asked" ? <Footnote>{`You asked for ${title}. An owner or admin decides, and you'll hear in Nexus.`}</Footnote> : null}
      {connections.length ? (
        <Section title="Accounts">
          {connections.map((c) => (
            <Row
              key={`${c.scope}:${c.account}`}
              label={c.name}
              detail={[c.scope === "org" ? `${org || "The organization"}'s` : "Yours", c.identity].filter(Boolean).join(" · ")}
              value={connectionStatus(c)}
              valueTone={c.status === "needs_reconnect" ? "foreground" : undefined}
            />
          ))}
        </Section>
      ) : null}
      <Section title="What it can do">
        {connector.operations.length ? null : <Empty>No operations.</Empty>}
        {connector.operations.map((op) => (
          <Row key={op.name} label={op.summary || op.name} detail={op.name} value={op.effect === "read" ? "Reads" : op.effect === "mutate" ? "Changes" : undefined} />
        ))}
      </Section>
      <Footnote>Connect it, sign in again or choose who may use it on a computer.</Footnote>
    </Page>
  );
}
