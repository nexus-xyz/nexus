/**
 * Account › Assistant on the phone (A4·B, AIPDAsstSettings): one row per section, in the desktop's order, with no
 * icons. A section with a page on the phone opens it, such as Integrations, Passwords and payments (A8) and Memory
 * (A16). Approvals (A9·g, h) opens Nexus UI's Assistant page (`/app/<org>/agent?view=…`) in Safari. A section with
 * no page on the phone yet (the board's Personality and Channels) is left out, not shown dimmed: App Review rejects
 * placeholders (guideline 2.1) and reads a feature it cannot open as a hidden one (5.6). No React Native, so vitest
 * runs it.
 */

export type AssistantSection = {
  label: string;
  /** One short line on what it holds, as the board writes it. */
  detail: string;
  /** Kept for the screen's type checks: no section is a placeholder any more. */
  soon?: never;
} & ({ href: string; url?: never } | { url: string; href?: never });

/** The sections as this sign-in shows them. `uiLink`: a path of Nexus UI for this organization; without it, its web sections are left out. */
export function assistantSections(uiLink?: (path: string) => string): AssistantSection[] {
  return [
    { label: "Integrations", detail: "Connections · Tools", href: "/integrations" },
    { label: "Proactivity", detail: "Dial · quiet hours", href: "/proactivity" },
    ...(uiLink ? [{ label: "Approvals", detail: "Three tiers", url: uiLink("/agent?view=approvals") }] : []),
    { label: "Passwords and payments", detail: "Logins · card", href: "/vault" },
    { label: "Memory", detail: "Things it knows · learning", href: "/assistant-memory" },
    { label: "Privacy", detail: "What it can see, and everything it did", href: "/assistant-privacy" },
  ];
}

/** The page's footer: where the web sections open. */
export function assistantFooter(sections: AssistantSection[]): string | undefined {
  return sections.some((section) => section.url) ? "Approvals opens Nexus on the web in Safari." : undefined;
}
