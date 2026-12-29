import { PDFDataRangeTransport } from 'pdfjs-dist/legacy/build/pdf.mjs';
import { RequestError } from '../api/failure.ts';
import { ChangedFile, fetchFile, type StoredFile, UnreadableFile } from './file.ts';

/** Bytes that are enough for the start of a small preview. */
const firstPart = 65_536;

/**
 * The server names the content of a file in this header, see docs/api-resources.md. The ETag is no use here: a
 * new title gives the file another name, and with it another ETag.
 */
const markOf = (response: Response) => response.headers.get('Depaper-File-Mark');

/** Milliseconds before each new attempt, when the connection has broken and nothing has arrived. */
const pauses = [0, 500, 2000];

interface Options {
  file: StoredFile;
  /** Loads only what PDF.js asks for. Otherwise the whole file follows in the background. */
  isSparing: boolean;
  signal: AbortSignal;
  /** The server did not send a part. The file waits for it until somebody calls `goOn`. */
  onLost: (error: Error) => void;
}

/**
 * Gives a file to PDF.js in the parts that it asks for. PDF.js can load an address itself, but when the
 * connection breaks it waits for ever. This one says so, and goes on at the same place later.
 */
export class FileParts extends PDFDataRangeTransport {
  private readonly options: Options;
  /** The mark of this file. Without it, the parts could belong to two files. */
  private readonly mark: string | null;
  private received = 0;
  private lost: (() => void)[] = [];

  private constructor(length: number, mark: string | null, options: Options) {
    super(length, null, options.isSparing);
    this.options = options;
    this.mark = mark;
  }

  /** Returns the whole file if the server does not send parts. */
  static async open(options: Options): Promise<FileParts | Uint8Array> {
    const { file, isSparing, signal } = options;
    const response = await fetchFile(file, signal, `bytes=0-${isSparing ? firstPart - 1 : ''}`);
    const [, length] = /\/(\d+)$/.exec(response.headers.get('Content-Range') ?? '') ?? [];
    if (response.status !== 206 || !length) return new Uint8Array(await response.arrayBuffer());
    const parts = new FileParts(Number(length), markOf(response), options);
    if (isSparing) parts.initialData = new Uint8Array(await response.arrayBuffer());
    else parts.follow(response);
    return parts;
  }

  /** Asks again for everything that did not arrive. Returns false if nothing is missing. */
  goOn(): boolean {
    const lost = this.lost.splice(0);
    for (const again of lost) again();
    return lost.length > 0;
  }

  /** PDF.js needs this part now, for example for a page far behind. */
  override requestDataRange(begin: number, end: number): void {
    if (this.options.signal.aborted) return;
    this.attempt(async () => {
      const response = await this.fetchPart(`${begin}-${end - 1}`);
      const part = new Uint8Array(await response.arrayBuffer());
      // The mark is right, so this is no other file. Something on the way has cut the answer.
      if (part.length !== end - begin) throw new UnreadableFile();
      if (!this.options.signal.aborted) this.onDataRange(begin, part);
    });
  }

  /** Loads a part of the same file as the parts before. */
  private async fetchPart(range: string): Promise<Response> {
    const { file, signal } = this.options;
    const response = await fetchFile(file, signal, `bytes=${range}`).catch((error) => {
      // The part begins behind the end of the file, so the server has a shorter one now.
      throw error instanceof UnreadableFile ? new ChangedFile() : error;
    });
    const isSame = markOf(response) === this.mark;
    if (isSame && response.status === 206) return response;
    await response.body?.cancel();
    throw isSame ? new UnreadableFile() : new ChangedFile();
  }

  private async attempt(step: () => Promise<void>, count = 0): Promise<void> {
    try {
      await step();
    } catch (error) {
      if (this.options.signal.aborted) return;
      const isKnown = [RequestError, UnreadableFile, ChangedFile].some((kind) => error instanceof kind);
      const pause = pauses[count];
      // The connection has broken during the answer. Another request says whether the server is away.
      if (!isKnown && pause !== undefined) {
        await new Promise((resolve) => setTimeout(resolve, pause));
        return this.options.signal.aborted ? undefined : this.attempt(step, count + 1);
      }
      this.lost.push(() => this.attempt(step));
      this.options.onLost(isKnown ? (error as Error) : new RequestError(undefined));
    }
  }

  /** Reads the file from its beginning to its end, and goes on where a broken connection has stopped. */
  private follow(first: Response): void {
    const { signal } = this.options;
    let response: Response | undefined = first;
    const step = async (): Promise<void> => {
      const { body } = response ?? (await this.fetchPart(`${this.received}-`));
      response = undefined;
      const start = this.received;
      try {
        for (const reader = body?.getReader(); reader; ) {
          const { done, value } = await reader.read();
          if (done || signal.aborted) break;
          this.received += value.length;
          this.onDataProgressiveRead(value);
        }
        if (this.received < this.length) throw new Error('The connection was lost');
      } catch (error) {
        // A weak connection breaks often. That is no reason to stop as long as something arrives.
        if (this.received > start && !signal.aborted) return step();
        throw error;
      }
      this.onDataProgressiveDone();
    };
    this.attempt(step);
  }
}
