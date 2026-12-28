// Starts the app. The page that loads this file is either web/index.html (the bundle's own host) or nexus.inc's page.
// This file keeps a fixed name and a short cache; it names the content-hashed files build.sh writes under assets/,
// which never change and are cached for a year. A script file, not an inline script, so nexus.inc's
// Content-Security-Policy (no inline scripts without its nonce) lets it run. It sets styles through the CSSOM, which
// that policy allows, never through markup.
const JS = new URL("__NEXUS_JS__", import.meta.url);
const WASM = new URL("__NEXUS_WASM__", import.meta.url);
// The fallback fonts for scripts the bundled fonts lack, fetched on first need (src/fonts.rs).
globalThis.__nexusFonts = new URL("assets/fonts/", import.meta.url).href;

// The WebAssembly downloads while the glue script loads: two requests at once, not one after the other. web/index.html
// starts it even before this file arrives.
const wasm = globalThis.__nexusWasm ?? fetch(WASM, { credentials: "same-origin" });

// The theme picked in Settings, on nexus.inc's React pages too (src/platform.rs, THEME). None: the system's.
function theme() {
  try { return localStorage.getItem("nexus.theme"); } catch { return null; }
}
const systemDark = matchMedia("(prefers-color-scheme: dark)").matches;
const picked = theme();
const dark = picked === "dark" || (picked !== "light" && systemDark);
const colors = dark
  ? { background: "#1c1c1e", sidebar: "#2c2c2e", edge: "0 0 0 1px #ffffff0f, 0 1px 3px #00000026", foreground: "#f2f2f4", muted: "#a1a1a6", button: "#f2f2f4", buttonText: "#111113" }
  : { background: "#f4f4f6", sidebar: "#ffffff", edge: "0 0 0 1px #0000000d, 0 1px 3px #0000000d", foreground: "#1c1c1e", muted: "#5c5c60", button: "#111113", buttonText: "#ffffff" };

function style(element, properties) {
  for (const [name, value] of Object.entries(properties)) element.style.setProperty(name, value);
  return element;
}

// Whether the address is a workspace's home (`<base>`, `<base>/<org>`), where a narrow window opens on the chat list,
// not a chat (`<base>/<org>/sessions/<id>`). The same rule as the app's (src/route.rs, app.rs `Phase::Starting`).
function home() {
  const base = (document.querySelector('meta[name="nexus-base"]')?.getAttribute("content") ?? "").trim().replace(/\/$/, "");
  let path = location.pathname;
  if (base && (path === base || path.startsWith(`${base}/`))) path = path.slice(base.length);
  else if (!base && /^\/app\/gpui(\/|$)/.test(path) && !document.querySelector('meta[name="nexus-base"]')) path = path.slice(9);
  const segments = path.split("/").filter(Boolean);
  return !(segments.length >= 3 && segments[1] === "sessions");
}

// The loading shell: the app's first frame (the workspace's empty frame), drawn by the page before the WebAssembly
// arrives. web/index.html has it in its markup; a page without one gets it here. Under 640 px wide it is one column,
// as in the app (app.rs, NARROW): the chat list's empty column on a home address, else the page colour.
function shell() {
  const narrow = innerWidth < 640;
  let element = document.getElementById("nexus-shell");
  if (!element) {
    element = style(document.createElement("div"), { position: "fixed", inset: "0", background: colors.background });
    element.id = "nexus-shell";
    element.setAttribute("aria-busy", "true");
    element.setAttribute("aria-label", "Opening Nexus");
    element.append(style(document.createElement("div"), {
      position: "absolute", top: "8px", bottom: "8px", left: "8px", width: "256px", "border-radius": "12px",
      background: colors.sidebar, "box-shadow": colors.edge,
    }));
    document.body.append(element);
  }
  const side = element.firstElementChild;
  // The page's own style follows the system; a theme that differs from it is painted over.
  if (dark !== systemDark) {
    style(document.documentElement, { background: colors.background });
    style(document.body, { background: colors.background });
    style(element, { background: colors.background });
    if (side) style(side, { background: colors.sidebar, "border-color": "transparent" });
  }
  if (narrow && side) {
    if (home()) {
      // Inline styles win over a page's own `display: none` for narrow windows, so nexus.inc's shell follows too.
      element.setAttribute("data-list", "");
      style(side, { display: "block", width: "auto", right: "8px" });
    } else {
      style(side, { display: "none" });
    }
  }
  return element;
}

// One clear state when the app cannot run or stops: what happened, and a Reload button.
function fatal(title, detail) {
  if (document.getElementById("nexus-fatal")) return;
  document.getElementById("nexus-shell")?.remove();
  const panel = style(document.createElement("div"), {
    position: "fixed", inset: "0", "z-index": "2147483647", display: "grid", "place-items": "center",
    background: colors.background, color: colors.foreground, font: "14px/1.5 system-ui, sans-serif",
  });
  panel.id = "nexus-fatal";
  panel.setAttribute("role", "alertdialog");
  panel.setAttribute("aria-labelledby", "nexus-fatal-title");
  const card = style(document.createElement("div"), { "max-width": "360px", padding: "24px", display: "grid", gap: "12px" });
  const heading = style(document.createElement("div"), { "font-size": "18px", "font-weight": "600" });
  heading.id = "nexus-fatal-title";
  heading.textContent = title;
  const text = style(document.createElement("div"), { color: colors.muted });
  text.textContent = detail;
  const reload = style(document.createElement("button"), {
    height: "36px", padding: "0 16px", border: "0", "border-radius": "10px", background: colors.button,
    color: colors.buttonText, font: "inherit", "font-weight": "500", cursor: "pointer", "justify-self": "start",
  });
  reload.textContent = "Reload";
  reload.addEventListener("click", () => location.reload());
  card.append(heading, text, reload);
  panel.append(card);
  document.body.append(panel);
  document.querySelector("canvas")?.setAttribute("aria-hidden", "true");
  // The app's text copy for screen readers (src/a11y.rs) would go on showing the stopped app's chats.
  document.getElementById("nexus-a11y")?.remove();
  reload.focus();
}

// The app's panic hook calls this (lib.rs). A trap that skips the hook surfaces as a RuntimeError.
globalThis.__nexusFatal = (message) => {
  console.error(message);
  fatal("Nexus stopped working", "Something went wrong in this tab. Reload to keep going; your sessions are saved.");
};
addEventListener("error", (event) => {
  if (event.error instanceof WebAssembly.RuntimeError) globalThis.__nexusFatal(String(event.error));
});
addEventListener("unhandledrejection", (event) => {
  if (event.reason instanceof WebAssembly.RuntimeError) globalThis.__nexusFatal(String(event.reason));
});
// GPUI's web platform found neither WebGPU nor WebGL2 (vendor/gpui_platform_web, platform.rs).
addEventListener("gpui-graphics-unavailable", (event) => {
  event.preventDefault();
  console.error(event.detail);
  fatal("This browser can't draw Nexus", "Nexus needs WebGPU or WebGL2. Turn on hardware acceleration in your browser's settings, or try a current Chrome, Edge, Firefox or Safari.");
});

// The browser took the graphics device away: a driver reset, a computer that slept, too many tabs. GPUI cannot draw
// into its canvas again. The first event is WebGPU's (vendor/gpui_renderer_wgpu, wgpu_context.rs), the second WebGL2's.
function graphicsLost() {
  fatal("Nexus lost its connection to the graphics card", "This can happen after your computer sleeps. Reload to keep going; your sessions are saved.");
}
addEventListener("gpui-graphics-lost", graphicsLost);
document.addEventListener("webglcontextlost", graphicsLost, true);

const loading = shell();
// The shell goes once GPUI has drawn its first frame into its canvas.
new MutationObserver((_, observer) => {
  const canvas = document.querySelector("canvas");
  if (!canvas) return;
  observer.disconnect();
  // GPUI reads keys and clicks from its canvas; focus it so the first click and keystroke land.
  canvas.tabIndex = 0;
  canvas.focus();
  requestAnimationFrame(() => requestAnimationFrame(() => loading.remove()));
}).observe(document.body, { childList: true, subtree: true });

try {
  const { default: init, panic_for_test } = await import(JS);
  await init({ module_or_path: wasm });
  // A real panic, for the browser tests of the state above.
  globalThis.__nexusPanicForTest = panic_for_test;
} catch (error) {
  console.error(error);
  if (!document.getElementById("nexus-fatal")) {
    fatal("Nexus could not start", navigator.onLine ? "This browser could not load Nexus. Reload to try again." : "You're offline. Reconnect, then reload.");
  }
}
