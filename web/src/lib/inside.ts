import { api, query } from "./api";
import type { Info } from "./playback";

/** How many seconds to ask for when nothing is there yet, so that something shows soon. */
const FIRST = 30;
/** And after that. */
const MORE = 120;
/** How long before the end of what is there to ask for more. */
const AHEAD = 45;
/** Milliseconds to wait after something went wrong. */
const PAUSE = 5000;

/** When it starts and ends in milliseconds, and what is said. */
type Line = [number, number, string];

/**
 * Subtitles that are inside a video file. They are spread over the whole file,
 * so this gets those of the next few minutes while the film plays.
 */
export class InsideTexts {
  private lines = new Map<string, Line>();
  private cues: VTTCue[] = [];
  /** The parts of the film that are there, in seconds. */
  private ready: { from: number; until: number }[] = [];
  private loading: { from: number; until: number; stop: AbortController } | null = null;
  private pausedUntil = 0;

  constructor(
    private track: TextTrack,
    private address: string,
    private length: number,
    private shift: number,
    /** Called when there is something new, or when it couldn't be read. */
    private changed: (failed: boolean) => void,
  ) {
    track.mode = "showing";
  }

  /** To call all the time while the film plays. */
  follow(time: number) {
    const at = Math.max(0, time - this.shift);
    const end = this.readyUntil(at);
    if (end - at > AHEAD || (this.length > 0 && end >= this.length - 1)) return;
    if (this.loading) {
      if (end >= this.loading.from && end < this.loading.until) return;
      this.loading.stop.abort();
    } else if (Date.now() < this.pausedUntil) return;
    void this.load(end, end > at ? MORE : FIRST);
  }

  move(shift: number) {
    this.shift = shift;
    this.clear();
    this.add([...this.lines.values()]);
  }

  close() {
    this.loading?.stop.abort();
    this.clear();
    this.track.mode = "disabled";
  }

  private readyUntil(at: number) {
    let end = at;
    for (const { from, until } of this.ready) if (from <= end && until > end) end = until;
    return end;
  }

  private async load(from: number, seconds: number) {
    const stop = new AbortController();
    const mine = { from, until: from + seconds, stop };
    this.loading = mine;
    let failed = false;
    try {
      const part = query({ from, seconds });
      const found = await api<{ until: number; lines: Line[] }>("GET", `${this.address}?${part}`, undefined, stop.signal);
      if (stop.signal.aborted) return;
      this.ready.push({ from, until: found.until });
      this.ready.sort((a, b) => a.from - b.from);
      // What is said across the border of two parts comes with both.
      const fresh = found.lines.filter((line) => !this.lines.has(line.join()));
      for (const line of fresh) this.lines.set(line.join(), line);
      this.add(fresh);
    } catch {
      if (stop.signal.aborted) return;
      failed = true;
      this.pausedUntil = Date.now() + PAUSE;
    }
    this.loading = null;
    this.changed(failed);
  }

  private add(lines: Line[]) {
    for (const [start, end, text] of lines) {
      const [from, until] = [start / 1000 + this.shift, end / 1000 + this.shift];
      if (until <= 0) continue;
      const cue = new VTTCue(Math.max(0, from), until, text);
      this.track.addCue(cue);
      this.cues.push(cue);
    }
  }

  private clear() {
    for (const cue of this.cues) this.track.removeCue(cue);
    this.cues = [];
  }
}

const language = (code: string) => {
  try {
    // Files have the older codes with three letters, such as "ger" for "de".
    return new Intl.Locale(code).language;
  } catch {
    return code;
  }
};

/** Which of the subtitles inside a file someone would most likely choose. */
export function likely(texts: Info["texts"]) {
  const full = texts.filter((text) => !text.forced);
  for (const own of navigator.languages) {
    const found = full.find((text) => text.language && language(text.language) === language(own));
    if (found) return found;
  }
  return full.find((text) => text.default) ?? (full.length === 1 ? full[0] : undefined);
}
