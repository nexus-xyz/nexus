#!/usr/bin/env node
// A fake Gateway for the signed-in Maestro flows in this folder. It answers the calls those flows make, after the
// debug-only API-key sign-in:
// - `GET /v1/tenants/me`: the account for the right key, and 401 for any other. The other `/v1` routes answer 401 to a
//   wrong key too, so a flow fails if the app stops sending it.
// - one chat model and its provider (`GET /v1/models`, `GET /v1/providers`).
// - a chat (`POST /v1/chat/sessions`, its messages as server-sent events). A message with "fail" in it fails the first
//   time it is sent and is answered the second time, so a flow can test Retry.
// - the lists a new Cloud session reads, no GitHub account, and `POST /v1/connections/github/oauth`, whose authorize
//   page is served here on `localhost`, another host than the app's Gateway, as GitHub is.
// - Nexus UI's account page (`/app/settings/account`), which the "Sign-in methods" row opens.
// - `GET /__test/requests`: each page request a browser made, and whether it carried a session (a cookie or a token).
// Every other path answers 404, never 401, so a screen that asks for more does not sign the app out.
//
//   FAKE_GATEWAY_KEY=<key> node fake-gateway.mjs [port]     (default port 8787, on 127.0.0.1 only)
import { createServer } from "node:http";
import { fileURLToPath } from "node:url";

/** The account the fake signs in to. The flows read the person's name back on Settings. */
export const ACCOUNT = {
  tenant: { id: "t_test", name: "Test Org", slug: "test-org", kind: "company", createdAt: "2026-01-01T00:00:00.000Z" },
  user: { id: "u_test", name: "Maestro Tester", email: "tester@example.com" },
  role: "owner",
};

/**
 * The one chat model, and its provider. With a provider known, the chat's AI consent keeps an Allow and asks once; with
 * none, it asks before every send (ai-consent.ts `agreeTo`).
 */
export const PROVIDER = { id: "fake", name: "Fake Provider" };
export const MODEL = {
  id: "fake/echo", object: "model", created: 0, owned_by: PROVIDER.id, provider: PROVIDER.id, name: "Fake Echo", family: "fake",
  status: "supported", allowed: true, surfaces: ["chat"],
};

/** What the fake answers to a chat message, and what a failed one says. */
export const reply = (content) => `The fake Gateway answered: ${content}`;
export const FAILED = "The fake Gateway failed this answer.";
/** The pages a browser opens, by path, which `/__test/requests` reports. */
export const PAGES = { "/app/settings/account": "Nexus account", "/fake-github/authorize": "Fake GitHub authorization" };

const NOW = "2026-01-01T00:00:00.000Z";

export function fakeGateway(key) {
  if (!key) throw new Error("fake-gateway: set FAKE_GATEWAY_KEY");
  const chats = new Map();
  const failedOnce = new Set();
  const requests = [];
  let next = 0;

  return createServer(async (request, response) => {
    const send = (status, body) => {
      response.writeHead(status, { "content-type": "application/json" });
      response.end(JSON.stringify(body));
    };
    const url = new URL(request.url ?? "/", "http://fake");
    const path = url.pathname;
    const route = `${request.method} ${path}`;

    if (request.method === "GET" && path in PAGES) {
      requests.push({ path, session: !!(request.headers.cookie || request.headers.authorization) });
      response.writeHead(200, { "content-type": "text/html; charset=utf-8" });
      return response.end(`<!doctype html><title>${PAGES[path]}</title><h1>${PAGES[path]}</h1>`);
    }
    if (route === "GET /__test/requests") return send(200, requests);
    if (!path.startsWith("/v1/")) return send(404, { error: { code: "not_found", message: `the fake Gateway has no ${route}` } });
    if (request.headers.authorization !== `Bearer ${key}`) return send(401, { error: { code: "unauthorized", message: "invalid API key" } });

    if (route === "GET /v1/tenants/me") return send(200, ACCOUNT);
    if (route === "GET /v1/models") return send(200, { object: "list", data: [MODEL] });
    if (route === "GET /v1/providers") return send(200, { object: "list", data: [PROVIDER] });
    if (route === "GET /v1/sessions") return send(200, { sessions: [], enabledCloudAgents: ["claude"] });
    if (route === "GET /v1/cloud/machines") return send(200, { machines: [] });
    if (route === "GET /v1/connections") return send(200, { connections: [] });
    if (route === "POST /v1/connections/github/oauth") {
      const port = (request.headers.host ?? "").split(":")[1] ?? "8787";
      return send(200, { authorizeUrl: `http://localhost:${port}/fake-github/authorize?state=fake` });
    }
    if (route === "POST /v1/chat/sessions") {
      const body = await json(request);
      const chat = { id: `chat_${++next}`, title: "", mode: body.mode ?? "chat", model: body.model ?? "nexus/auto", archived: false, messageCount: 0, costUsd: 0, createdAt: NOW, updatedAt: NOW, messages: [] };
      chats.set(chat.id, chat);
      const { messages: _, ...summary } = chat;
      return send(201, summary);
    }
    const chatPath = /^\/v1\/chat\/sessions\/([^/]+)(\/messages)?$/.exec(path);
    const chat = chatPath && chats.get(decodeURIComponent(chatPath[1]));
    if (chat && request.method === "GET" && !chatPath[2]) return send(200, chat);
    if (chat && request.method === "POST" && chatPath[2]) return answer(chat, await json(request), response, failedOnce, () => ++next);

    send(404, { error: { code: "not_found", message: `the fake Gateway has no ${route}` } });
  });
}

/** The answer to one chat message, as Gateway streams it: the stored question, the text, then the stored answer. */
function answer(chat, body, response, failedOnce, id) {
  const content = String(body.content ?? "");
  const event = (data) => response.write(`data: ${JSON.stringify(data)}\n\n`);
  const chunk = (delta, nexus) => ({ id: "chunk", object: "chat.completion.chunk", created: 0, model: "fake", choices: [{ index: 0, delta, finish_reason: null }], ...(nexus && { nexus }) });
  const question = { id: `msg_${id()}`, sessionId: chat.id, role: "user", content, status: "complete", createdAt: NOW };
  response.writeHead(200, { "content-type": "text/event-stream", "cache-control": "no-cache" });
  event(chunk({}, { question }));
  if (/fail/i.test(content) && !failedOnce.has(content)) {
    failedOnce.add(content);
    event({ error: { message: FAILED, code: "upstream_failed" } });
    return response.end();
  }
  const text = reply(content);
  for (const word of text.split(/(?<= )/)) event(chunk({ content: word }));
  const message = { id: `msg_${id()}`, sessionId: chat.id, role: "assistant", content: text, status: "complete", model: "fake", createdAt: NOW };
  chat.messages.push(question, message);
  chat.messageCount = chat.messages.length;
  if (!chat.title) chat.title = content.slice(0, 40);
  const { messages: _, ...session } = chat;
  event(chunk({}, { session, message }));
  response.write("data: [DONE]\n\n");
  response.end();
}

async function json(request) {
  let text = "";
  for await (const part of request) text += part;
  return text ? JSON.parse(text) : {};
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  const port = Number(process.argv[2] ?? 8787);
  fakeGateway(process.env.FAKE_GATEWAY_KEY).listen(port, "127.0.0.1", () => console.log(`fake Gateway on http://127.0.0.1:${port}`));
}
