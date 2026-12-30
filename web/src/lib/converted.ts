import { ApiError } from "./api";

/** Seconds to load before pausing, so that the server doesn't convert what nobody may watch. */
const AHEAD = 60;
/** How often to go on after the stream broke off without bringing anything new. */
const TRIES = 3;

/** Part of a video, from some moment to its end. */
export interface Part {
  url: string;
  from: number;
}

type Source = MediaSource & { streaming?: boolean };
type SourceClass = new () => Source;

const pause = (milliseconds: number) => new Promise((done) => setTimeout(done, milliseconds));

/**
 * Plays a video while the server converts it.
 *
 * It arrives as one long stream that can begin at any moment. Browsers can't
 * skip inside such a stream, so this hands them the pieces itself. That also
 * makes the player's clock the film's own, wherever the stream began.
 */
export class Converted {
  /** What to use as the address of the video. */
  readonly address: string;
  private source: Source;
  private opened: Promise<void>;
  private buffer?: SourceBuffer;
  private run = new AbortController();
  /** Where the current stream begins, and what it was started for. */
  private from = 0;
  private wanted = 0;
  /** If what is loaded belongs to the current stream. */
  private fresh = false;
  /** If the player went to where the current stream was started for. */
  private there = false;

  constructor(
    private video: HTMLVideoElement,
    private type: string,
    length: number,
    /** Finds the stream that contains a moment. */
    private part: (at: number) => Promise<Part>,
    private failed: (error: unknown) => void,
  ) {
    // iPhones only have the first one.
    const { ManagedMediaSource, MediaSource } = window as { ManagedMediaSource?: SourceClass; MediaSource?: SourceClass };
    const Kind = ManagedMediaSource ?? MediaSource;
    if (!Kind) throw new Error("This browser is too old to play this video.");
    if (ManagedMediaSource) video.disableRemotePlayback = true;
    this.source = new Kind();
    this.address = URL.createObjectURL(this.source);
    this.opened = new Promise((done) => {
      const open = () => {
        this.source.duration = length > 0 ? length : Infinity;
        done();
      };
      this.source.addEventListener("sourceopen", open, { once: true });
    });
  }

  close() {
    this.run.abort();
    URL.revokeObjectURL(this.address);
  }

  /** To call whenever the player skips. */
  skipped() {
    const at = this.video.currentTime;
    if (!this.covers(at)) return void this.load(at);
    this.wanted = at;
    this.reach();
  }

  /** Whether a moment is loaded, or will be very soon. */
  private covers(at: number) {
    let end = this.from;
    const { buffered } = this.video;
    for (let index = 0; this.fresh && index < buffered.length; index++) {
      if (at >= buffered.start(index) - 0.5 && at < buffered.end(index)) return true;
      end = Math.max(end, buffered.end(index));
    }
    return at >= end && at <= Math.max(end, this.wanted) + 5;
  }

  async load(at: number) {
    this.run.abort();
    this.run = new AbortController();
    const { signal } = this.run;
    this.fresh = this.there = false;
    this.from = this.wanted = at;
    try {
      let next = at;
      for (let tries = 0; ; ) {
        const complete = await this.receive(next, signal);
        if (complete) break;
        // The server stops when nobody watches for a while, and connections
        // break. Go on from there once more is needed.
        const end = this.loadedUntil();
        tries = end > next + 1 ? 0 : tries + 1;
        if (tries >= TRIES) throw new Error("The connection to Porchside broke. Try again.");
        next = end;
        do {
          await pause(500);
          signal.throwIfAborted();
        } while (this.enough());
      }
      if (this.source.readyState === "open") this.source.endOfStream();
    } catch (error) {
      if (!signal.aborted) this.failed(error);
    }
  }

  /** Loads from a moment on. The answer is whether that went on until the end. */
  private async receive(at: number, signal: AbortSignal) {
    const { url, from } = await this.part(at);
    signal.throwIfAborted();
    const response = await fetch(url, { signal });
    if (!response.ok || !response.body) {
      const problem = await response.json().catch(() => null);
      throw new ApiError(response.status, problem?.error ?? "This video can't be converted.");
    }
    await this.opened;
    const buffer = (this.buffer ??= this.source.addSourceBuffer(this.type));
    await this.settled(buffer, signal);
    if (!this.fresh) {
      this.from = from;
      buffer.remove(0, Infinity);
      await this.settled(buffer, signal);
    }
    // Forgets half a piece, if the last stream was stopped in the middle of one.
    buffer.abort();
    buffer.timestampOffset = from;
    this.fresh = true;

    const reader = response.body.getReader();
    for (;;) {
      const piece = await reader.read().catch(() => null);
      signal.throwIfAborted();
      if (!piece) return false;
      if (piece.done) return true;
      await this.add(buffer, piece.value, signal);
      while (this.enough()) {
        await pause(500);
        signal.throwIfAborted();
      }
    }
  }

  /** Where what is loaded around the current moment ends. */
  private loadedUntil() {
    const { buffered, currentTime } = this.video;
    const at = this.there ? currentTime : this.wanted;
    for (let index = 0; index < buffered.length; index++) {
      if (at >= buffered.start(index) - 0.5 && at < buffered.end(index)) return buffered.end(index);
    }
    return at;
  }

  private async settled(buffer: SourceBuffer, signal: AbortSignal) {
    if (buffer.updating) await new Promise((done) => buffer.addEventListener("updateend", done, { once: true }));
    signal.throwIfAborted();
  }

  private async add(buffer: SourceBuffer, piece: BufferSource, signal: AbortSignal) {
    for (;;) {
      try {
        buffer.appendBuffer(piece);
        break;
      } catch (error) {
        // Browsers drop what was watched by themselves, so there is room again soon.
        if (!(error instanceof DOMException) || error.name !== "QuotaExceededError") throw error;
        await pause(500);
        signal.throwIfAborted();
      }
    }
    await this.settled(buffer, signal);
    this.reach();
  }

  /**
   * Goes to the wanted moment as soon as there is something to show. Waiting
   * for that saves a skip, and skipping twice in a row can freeze WebKit on
   * Linux.
   */
  reach() {
    const { buffered, currentTime, readyState } = this.video;
    if (!this.fresh || !buffered.length || !readyState) return;
    const at = this.there ? currentTime : this.wanted;
    const first = buffered.start(0);
    this.there = true;
    // The first picture comes a fraction late, and some browsers would wait
    // forever for what is missing before it. They also round the clock, so go
    // a little further than exactly there.
    const to = first > at && first - at < 0.5 ? first + 0.001 : at;
    if (Math.abs(to - currentTime) > 0.0005) this.video.currentTime = to;
  }

  private enough() {
    const { buffered, currentTime } = this.video;
    const ahead = buffered.length ? buffered.end(buffered.length - 1) - currentTime : 0;
    // iPhones say when they want to save power.
    return ahead > AHEAD || (ahead > 10 && this.source.streaming === false);
  }
}
