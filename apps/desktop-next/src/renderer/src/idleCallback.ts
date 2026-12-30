// WebKit needs the same fallback when the desktop page runs in a browser preview.
window.requestIdleCallback ??= (run) => window.setTimeout(run, 200, { didTimeout: false, timeRemaining: () => 10 })
window.cancelIdleCallback ??= (id) => clearTimeout(id)
