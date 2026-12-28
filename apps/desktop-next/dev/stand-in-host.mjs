#!/usr/bin/env node
// An engine that fails to start, for the tests of how the app says so (src/host/localFailure.test.ts). FAIL_AS says how.
// NEXUS_HOST_BINARY=dev/stand-in-host.mjs FAIL_AS=crash npm run dev shows the same in the window.
const at = (flag) => process.argv[process.argv.indexOf(flag) + 1]
const say = (line, code) => (process.stderr.write(`nexus-host: ${line}\n`), process.exit(code))
const SAID = {
  'no-permission': `Could not create ${at('--data')}: Permission denied (os error 13)`,
  'disk-full': `Could not create ${at('--data')}: No space left on device (os error 28)`,
  'path-too-long': `Could not listen on ${at('--socket')}: path must be shorter than SUN_LEN`,
  'already-running': 'A Nexus host is already running for this user.',
}
const failAs = process.env.FAIL_AS
if (failAs in SAID) say(SAID[failAs], 1)
else if (failAs === 'crash') {
  process.stderr.write("thread 'main' panicked at src/lib.rs:1:\nstand-in crash, token abc123abc123abc123abc123abc123abc123\n")
  process.kill(process.pid, 'SIGSEGV')
} else if (failAs === 'hang') setInterval(() => {}, 1000)
else process.exit(1)
