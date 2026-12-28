import type { AgentWriteSetting, ChatWriteSetting, Connection, ConnectorAvailability, ConnectorRequestList, ConnectorSummary, TeamSummary } from "@nexus/kit";
import { Stack, useFocusEffect } from "expo-router";
import { useCallback, useState } from "react";
import { connectorLabel } from "@/activity";
import { useAuth, useCore, useStored } from "@/auth";
import { haptic } from "@/haptics";
import { ConnectorMark } from "@/connector-mark";
import { connectorRow, accountServices, accountsLine, askState, byOffer, canDo, canDoLine, connectorAction, integrationsOn, PREVIEW_NOTE, requestsCount, whoLine } from "@/integrations";
import { Empty, Footnote, LargeTitle, Loading, Page, Row, Section } from "@/list";
import { CustomizeTabs, useCustomize } from "@/customize-tabs";
import { openWeb } from "@/web-links";

/**
 * Integrations, as brand v5's P11·C draws it on the phone: the title in the list, then the connectors this Gateway
 * offers, each with who may use it in the organization (owners and admins read the organization's choice; a member
 * whether it is on for them) and what it waits on from you (Connect, Sign in again). A connector opens its own page
 * (`integration/[name]`). Customize also links directly to Nexus on the web, in Safari, to connect an account. An owner
 * or admin gets the Requests row with its count, which opens the Requests view in Nexus on the web; a member's
 * connector that is off says Ask, or Asked while their request waits. MCP servers are left out: Gateway has none to
 * list yet.
 * The connectors this Gateway does not offer follow under "In preview", as Nexus UI and desktop list them.
 * With `EXPO_PUBLIC_NEXUS_INTEGRATIONS=on` (Assistant board A6), it starts with your accounts: one row per
 * service, its accounts inside, and what Nexus can do with it, in Nexus UI's words.
 */
const A6 = integrationsOn(process.env.EXPO_PUBLIC_NEXUS_INTEGRATIONS);

export default function Integrations() {
  const customize = useCustomize();
  const core = useCore();
  const { orgName, uiLink, readConnectorCatalog } = useAuth();
  const cache = useStored<ConnectorSummary[]>("cache", "connectors");
  const [connectors, setConnectors] = useState<ConnectorSummary[] | null>(() => cache.load() ?? null);
  const [availability, setAvailability] = useState<ConnectorAvailability[]>([]);
  const [connections, setConnections] = useState<Connection[]>([]);
  const [teams, setTeams] = useState<TeamSummary[]>([]);
  // A6: the organization's agent writes and your own setting; undefined when off or not loaded, so no write is claimed.
  const [chat, setChat] = useState<ChatWriteSetting | undefined>();
  const [mine, setMine] = useState<AgentWriteSetting | undefined>();
  const [requests, setRequests] = useState<ConnectorRequestList | undefined>();
  const [error, setError] = useState<string | null>(null);
  const load = useCallback(() => {
    readConnectorCatalog().then(
      (r) => {
        setConnectors(r.connectors);
        cache.save(r.connectors);
        setError(null);
      },
      (e: Error) => setError(e.message),
    );
    // Each on its own, and each may be refused (a member reads no availability; an older Gateway has no connections).
    core.connectorAvailability().then((r) => setAvailability(r.connectors), () => setAvailability([]));
    core.connections().then((r) => setConnections(r.connections), () => setConnections([]));
    core.teams().then((r) => setTeams(r.teams), () => undefined);
    // An admin reads the organization's requests, a member their own; an older Gateway has none.
    core.connectorRequests().then(setRequests, () => setRequests(undefined));
    if (A6) {
      core.chatWrites().then(setChat, () => setChat(undefined));
      core.agentWrites().then(setMine, () => setMine(undefined));
    }
  }, [core, cache, readConnectorCatalog]);
  useFocusEffect(load);
  const openPage = async (path: string) => {
    if (!uiLink) return;
    haptic("tap");
    if (await openWeb(uiLink(path))) return load();
    haptic("error");
    setError("Nexus on the web didn’t open. Try again.");
  };
  if (!connectors && !error && !customize) return <Loading alone />;
  const { offered, preview } = byOffer(connectors ?? []);
  const teamName = (slug: string) => teams.find((t) => t.slug === slug)?.name ?? slug;
  // Only an owner or admin reads the organization's choices: the phone knows one by that.
  const admin = availability.length > 0;
  const held = requestsCount(requests?.held);
  return (
    <Page onRefresh={load}>
      <Stack.Screen options={{ headerTitle: "", headerBackButtonDisplayMode: "default" }} />
      {customize ? <CustomizeTabs /> : <LargeTitle>Integrations</LargeTitle>}
      {!connectors && !error ? <Loading /> : null}
      {error ? <Footnote tone="danger">{error}</Footnote> : null}
      {admin && held ? (
        <Section footer="Approve or decline them in Nexus on the web.">
          <Row icon="connector" label="Requests" value={held} valueTone="foreground" onPress={uiLink ? () => void openPage("/settings/connectors?view=requests") : undefined} accessibilityHint="Opens the requests in Nexus on the web, in Safari" />
        </Section>
      ) : null}
      {A6 && connections.length ? (
        <Section title={accountsLine(connections)} footer={customize && uiLink ? "Manage connected accounts in Nexus on the web, in Safari." : "Connect, sign in again or disconnect on a computer."}>
          {accountServices(connections, connectorLabel).map((s) => (
            <Row
              key={s.connector}
              leading={<ConnectorMark mark={connectors?.find((c) => c.name === s.connector)?.icon} />}
              label={connectors?.find((c) => c.name === s.connector)?.displayName || connectorLabel(s.connector)}
              detail={s.value === "Sign in again" ? "Nexus cannot use it until you sign in again." : canDoLine(canDo(s.connector, chat, mine), orgName ?? "")}
              value={s.value}
              valueTone={s.value === "Sign in again" ? "foreground" : undefined}
              href={{ pathname: "/integration/[name]", params: { name: s.connector } }}
            />
          ))}
        </Section>
      ) : null}
      <Section title={offered.length ? `Connectors · ${offered.length}` : "Connectors"} footer={customize && uiLink ? "Connect opens Nexus on the web in Safari." : "Connect accounts and choose who may use them on a computer."}>
        {connectors && !offered.length ? <Empty>No connectors on this Gateway yet.</Empty> : null}
        {offered.map((c) => {
          const row = connectorRow(c, whoLine(availability.find((a) => a.name === c.name), c.usable, orgName ?? "", teamName));
          const action = connectorAction(c, connections);
          const openConnection = customize && uiLink && (action === "Connect" || action === "Sign in again");
          return (
            <Row
              key={c.name}
              leading={<ConnectorMark mark={row.mark} />}
              label={row.label}
              detail={row.detail}
              value={action ?? (admin ? undefined : askState(c, requests?.requests ?? []))}
              valueTone={openConnection || action === "Sign in again" ? "foreground" : undefined}
              href={openConnection ? undefined : { pathname: "/integration/[name]", params: { name: c.name } }}
              accessibilityHint={openConnection ? "Opens account authorization in Nexus on the web, in Safari" : undefined}
              onPress={openConnection ? () => void openPage(`/settings/connectors?open=${encodeURIComponent(c.name)}`) : undefined}
            />
          );
        })}
      </Section>
      {preview.length ? (
        <Section title={`In preview · ${preview.length}`} footer={PREVIEW_NOTE}>
          {preview.map((c) => (
            <Row
              key={c.name}
              leading={<ConnectorMark mark={c.icon} />}
              label={c.displayName || connectorLabel(c.name)}
              detail={[c.category, c.purpose || c.description].filter(Boolean).join(" · ") || undefined}
              href={{ pathname: "/integration/[name]", params: { name: c.name } }}
            />
          ))}
        </Section>
      ) : null}
    </Page>
  );
}
