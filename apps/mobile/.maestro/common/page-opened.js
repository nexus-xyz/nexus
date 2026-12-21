// Fails unless a browser asked the fake Gateway (test-gateway/fake-gateway.mjs) for PAGE. SESSION says what that
// request must carry: "none" (no cookie, no token), "present", or "any".
const requests = json(http.get(`${GATEWAY_URL}/__test/requests`).body).filter((request) => request.path === PAGE);
if (!requests.length) throw new Error(`no browser opened ${PAGE} on the fake Gateway yet`);
if (SESSION === "none" && requests.some((request) => request.session)) throw new Error(`${PAGE} opened with a Nexus session`);
if (SESSION === "present" && !requests.some((request) => request.session)) throw new Error(`${PAGE} opened with no Nexus session`);
output.opened = requests.length;
