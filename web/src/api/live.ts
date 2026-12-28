/** Seconds between two attempts to connect. */
const pauses = [1, 2, 4, 8, 15, 30, 60];
/** Milliseconds. The server says something every 30 seconds, so a connection that is silent for longer is dead. */
const longestSilence = 75_000;
/** Milliseconds. After this time, the end of a connection says nothing about the next one. */
const goodTime = 60_000;

/** A message of the server, see docs/live-connection.md. */
export interface LiveMessage {
  type: string;
  data?: unknown;
}

/** The part of WebSocket that is used here. */
export type Socket = Pick<WebSocket, 'close' | 'onclose' | 'onmessage' | 'send'>;

interface Options {
  open: () => Socket;
  onMessage: (message: LiveMessage) => void;
  /** Messages come from now on, or they do not come any more. What happened between, no message tells. */
  onChange: (isOpen: boolean) => void;
}

/**
 * Keeps a connection to the server that brings messages, and opens it again
 * with growing pauses. Some proxies do not let it through, so nothing may need
 * it: whoever wants to know something asks the server while it is not open.
 */
export class LiveConnection {
  private socket: Socket | undefined;
  private isWanted = false;
  private isHeard = false;
  private attempt = 0;
  private openedAt = 0;
  private lastMessage = 0;
  private timer: ReturnType<typeof setTimeout> | undefined;
  private readonly options: Options;

  constructor(options: Options) {
    this.options = options;
  }

  /** The first message proves that the connection works. A proxy can open one that leads nowhere. */
  get isOpen(): boolean {
    return this.isHeard;
  }

  send(message: LiveMessage): void {
    if (!this.socket || !this.isHeard) throw new Error('The live connection is closed');
    this.socket.send(JSON.stringify(message));
  }

  /** The server is there, and the user has a session. */
  start(): void {
    this.isWanted = true;
    this.attempt = 0;
    if (!this.socket) this.connect();
  }

  stop(): void {
    this.isWanted = false;
    this.end();
    clearTimeout(this.timer);
  }

  /** For a page that comes back. The timers of a hidden page are slow, and those of a sleeping computer stand still. */
  check(): void {
    if (!this.isWanted) return;
    if (!this.socket) this.connect();
    else if (Date.now() - this.lastMessage > longestSilence) this.lose();
  }

  /** For a computer with a new network. The old connection is probably dead, and nobody says so. */
  renew(): void {
    if (!this.isWanted) return;
    this.attempt = 0;
    this.end();
    this.connect();
  }

  private connect(): void {
    clearTimeout(this.timer);
    this.openedAt = Date.now();
    this.lastMessage = this.openedAt;
    let socket: Socket;
    try {
      socket = this.options.open();
    } catch {
      // A browser can refuse the address because of its rules for the page.
      this.tryLater();
      return;
    }
    this.socket = socket;
    socket.onmessage = ({ data }) => {
      this.lastMessage = Date.now();
      this.watch();
      if (!this.isHeard) {
        this.isHeard = true;
        this.options.onChange(true);
      }
      this.options.onMessage(JSON.parse(data));
    };
    socket.onclose = () => this.lose();
    this.watch();
  }

  /** Ends a connection that does not say anything any more. */
  private watch(): void {
    clearTimeout(this.timer);
    this.timer = setTimeout(() => this.lose(), longestSilence);
  }

  private lose(): void {
    if (Date.now() - this.openedAt > goodTime) this.attempt = 0;
    this.end();
    this.tryLater();
  }

  private tryLater(): void {
    const pause = pauses[Math.min(this.attempt, pauses.length - 1)] ?? 60;
    this.attempt += 1;
    clearTimeout(this.timer);
    this.timer = setTimeout(() => this.connect(), pause * 1000);
  }

  private end(): void {
    const { socket, isHeard } = this;
    this.socket = undefined;
    this.isHeard = false;
    if (socket) {
      socket.onmessage = null;
      socket.onclose = null;
      socket.close();
    }
    if (isHeard) this.options.onChange(false);
  }
}
