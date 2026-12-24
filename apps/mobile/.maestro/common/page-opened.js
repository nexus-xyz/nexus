// Reads whether a browser asked the fake Gateway (test-gateway/fake-gateway.mjs) for PAGE. It sets output.opened to the
// number of such requests, and output.wrongSession when one carries the wrong session for SESSION: "none" (no cookie,
// no token), "present", or "any". page-opened.yaml asks until a request arrives, then asserts both.
const requests = json(http.get(`${GATEWAY_URL}/__test/requests`).body).filter((request) => request.path === PAGE);
output.opened = requests.length;
output.wrongSession =
  (SESSION === "none" && requests.some((request) => request.session)) ||
  (SESSION === "present" && requests.length > 0 && !requests.some((request) => request.session));
