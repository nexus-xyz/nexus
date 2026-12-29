import { worker } from './worker'

// Main checks all replies. Only this process loads the project's tools.
const port = process.parentPort
const receive = worker((message) => port.postMessage(message), () => process.exit(0))
port.on('message', ({ data }) => receive(data))
