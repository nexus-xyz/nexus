// Sockets. A transport opens one to its server, and the client moves whole text frames over it.

export interface SocketEvents {
  /** The socket takes frames now. */
  open(): void;
  text(text: string): void;
  /** The end. The close code, when the server sent one. */
  closed(code?: number): void;
}

export interface Socket {
  send(text: string): void;
  /** Closes with 1000. No event comes after it. */
  close(): void;
}

export interface Transport {
  /** Opens a new socket. It calls `events` later, never before it returns. */
  open(events: SocketEvents): Socket;
}

/** Codes the browser makes up when the server sent none: no code, and a dropped connection. */
const NO_CODE = [1005, 1006];
const SECURE = /^wss:\/\//i;
const THIS_COMPUTER = /^ws:\/\/(?:localhost|127(?:\.\d{1,3}){3}|\[::1\])(?::\d+)?(?:[/?#]|$)/i;

/**
 * The WebSocket of a browser, a phone or Node. `url` is `wss://…`. Plain `ws://` is for this computer only, so a wrong
 * address never sends a token in clear text.
 */
export function webSocketTransport(url: string, Socket: new (url: string) => WebSocket = WebSocket): Transport {
  if (!SECURE.test(url) && !THIS_COMPUTER.test(url)) throw new Error("The server's address is not secure: wss is required.");
  return {
    open(events) {
      const socket = new Socket(url);
      socket.onopen = () => events.open();
      socket.onmessage = ({ data }) => {
        if (typeof data === "string") events.text(data);
      };
      socket.onclose = ({ code }) => events.closed(NO_CODE.includes(code) ? undefined : code);
      return {
        send: (text) => socket.send(text),
        close() {
          socket.onopen = socket.onmessage = socket.onclose = null;
          socket.close(1000);
        },
      };
    },
  };
}

/** The one message on a port that is not a frame. Either side sends it when its connection ends. */
export interface PortClosed {
  /** The WebSocket close code, or `null` when there was none. */
  closed: number | null;
}

/**
 * A `MessagePort` to a process that holds the real connection, such as Electron's main process. `connect` gives a new
 * port for each connection. Each message is one frame, as text and unchanged. A connection that ends sends
 * `PortClosed`, so the client reads the server's close code as on a WebSocket.
 */
export function messagePortTransport(connect: () => MessagePort | Promise<MessagePort>): Transport {
  return {
    open(events) {
      let port: MessagePort | undefined;
      let over = false;
      const end = (code?: number) => {
        if (over) return;
        over = true;
        port?.close();
        events.closed(code);
      };
      const start = (opened: MessagePort) => {
        port = opened;
        if (over) {
          opened.postMessage({ closed: 1000 } satisfies PortClosed);
          opened.close();
          return;
        }
        opened.onmessage = ({ data }: MessageEvent<unknown>) => {
          if (over) return;
          if (typeof data === "string") events.text(data);
          else if (typeof data === "object" && data !== null && "closed" in data) {
            end(typeof data.closed === "number" ? data.closed : undefined);
          }
        };
        // The other process is gone. Older browsers do not say so, and the client's ping notices it there.
        opened.addEventListener("close", () => end());
        events.open();
      };
      Promise.resolve().then(connect).then(start, () => end());
      return {
        send: (text) => port?.postMessage(text),
        close() {
          if (over) return;
          over = true;
          port?.postMessage({ closed: 1000 } satisfies PortClosed);
          port?.close();
        },
      };
    },
  };
}
