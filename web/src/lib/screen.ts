import { query } from "./api";

export interface Way {
  port: number;
  kind: "rdp" | "vnc";
  needs: "nothing" | "password" | "account";
}
export interface Ways {
  ways: Way[];
  /** The SSH server on the device doesn't pass connections on. */
  blocked: boolean;
  username: string;
}

export interface Pointer {
  x: number;
  y: number;
  /** Empty while the pointer is hidden. */
  picture: string;
}

interface Hears {
  size: (width: number, height: number) => void;
  pointer: (pointer: Pointer) => void;
  copied: (text: string) => void;
  /** `signIn` means that another password may work. */
  ended: (error: string, signIn: boolean) => void;
}

interface Part {
  x: number;
  y: number;
  picture: Blob;
}

/** One message has all the parts of a screen that changed. */
export function parts(data: ArrayBuffer): Part[] {
  const [view, found]: [DataView, Part[]] = [new DataView(data), []];
  for (let at = 0; at < data.byteLength; ) {
    const length = view.getUint32(at + 8);
    found.push({ x: view.getUint16(at), y: view.getUint16(at + 2), picture: new Blob([data.slice(at + 12, at + 12 + length)]) });
    at += 12 + length;
  }
  return found;
}

/** Devices don't take more letters than this at once. */
const MOST_COPIED = 1024 * 1024;

/** Shows the screen of a device on a canvas, and passes on what is done there. */
export class RemoteScreen {
  private socket: WebSocket;
  /** Pictures take a moment to unpack, and have to stay in order. */
  private work = Promise.resolve();
  private opened = false;
  private over = false;
  private held = new Map<string, string>();
  private place = { x: 0, y: 0, buttons: 0 };

  constructor(
    device: number,
    way: Way,
    signIn: { username: string; password: string; width: number; height: number },
    private canvas: HTMLCanvasElement,
    private hears: Hears,
  ) {
    const address = `/api/devices/${device}/screen/open?${query({ port: way.port })}`;
    this.socket = new WebSocket(`${location.origin.replace("http", "ws")}${address}`);
    this.socket.binaryType = "arraybuffer";
    this.socket.onopen = () => {
      this.opened = true;
      this.send(signIn);
    };
    this.socket.onmessage = ({ data }) => {
      this.work = this.work.then(() => (typeof data === "string" ? this.hear(JSON.parse(data)) : this.draw(data))).catch(() => {});
    };
    this.socket.onclose = () => {
      this.work = this.work.then(() => this.end(this.opened ? "The connection was closed." : "The screen couldn't be opened."));
    };
  }

  private hear(told: { type: string; width: number; height: number; text: string; error: string; sign_in: boolean } & Pointer) {
    if (this.over) return;
    if (told.type === "size") {
      [this.canvas.width, this.canvas.height] = [told.width, told.height];
      this.hears.size(told.width, told.height);
    } else if (told.type === "cursor") this.hears.pointer(told);
    else if (told.type === "copied") this.hears.copied(told.text);
    else if (told.type === "ended") this.end(told.error, told.sign_in);
  }

  private async draw(data: ArrayBuffer) {
    if (this.over) return;
    const all = parts(data);
    const pictures = await Promise.all(all.map(({ picture }) => createImageBitmap(picture)));
    const context = this.canvas.getContext("2d", { alpha: false })!;
    pictures.forEach((picture, index) => {
      context.drawImage(picture, all[index].x, all[index].y);
      picture.close();
    });
    this.send({ type: "drawn" });
  }

  private end(error: string, signIn = false) {
    if (this.over) return;
    this.over = true;
    this.socket.close();
    this.hears.ended(error, signIn);
  }

  private send(what: object) {
    if (this.socket.readyState === WebSocket.OPEN) this.socket.send(JSON.stringify(what));
  }

  /** `buttons` is 1 for the left, 2 for the middle and 4 for the right one. */
  point(x: number, y: number, buttons = 0) {
    x = Math.round(Math.min(Math.max(x, 0), this.canvas.width - 1));
    y = Math.round(Math.min(Math.max(y, 0), this.canvas.height - 1));
    const same = this.place.x === x && this.place.y === y && this.place.buttons === buttons;
    this.place = { x, y, buttons };
    if (!same) this.send({ type: "pointer", x, y, buttons });
  }

  click(x: number, y: number, button = 1) {
    this.point(x, y);
    this.point(x, y, button);
    this.point(x, y);
  }

  wheel(x: number, y: number) {
    if (x || y) this.send({ type: "wheel", x, y });
  }

  key(code: string, key: string, down: boolean) {
    // Windows presses Control as well when someone holds AltGr, and what is
    // typed with it is already the right symbol.
    if (key === "AltGraph") return this.letGo();
    // A letter that began with Shift may end without it.
    if (down) this.held.set(code, key);
    else {
      key = this.held.get(code) ?? key;
      this.held.delete(code);
    }
    this.send({ type: "key", code, key, down });
  }

  press(...keys: [code: string, key: string][]) {
    for (const [code, key] of keys) this.key(code, key, true);
    for (const [code, key] of keys.toReversed()) this.key(code, key, false);
  }

  type = (text: string) => this.send({ type: "text", text });
  /** Whether the text isn't too long for it. */
  copy(text: string) {
    if (text.length > MOST_COPIED) return false;
    this.send({ type: "copied", text });
    return true;
  }

  /** Whether a key such as Control is held down there right now. */
  holds = (key: string) => [...this.held.values()].includes(key);

  /** Someone who goes to another window lets go of the keys there. */
  letGo = () => {
    for (const [code, key] of this.held) this.key(code, key, false);
    if (this.place.buttons) this.point(this.place.x, this.place.y);
  };

  close() {
    this.over = true;
    this.socket.close();
  }
}

const ownMac = /Mac|iPhone|iPad/.test(navigator.platform);

/**
 * Copying is Command and C on a Mac, but Control and C everywhere else. Hands
 * know their own keyboard, so the keys change places if the device is different.
 */
export function translate(event: KeyboardEvent, os: string): [code: string, key: string] {
  const { code, key } = event;
  const toMac = os === "macos";
  if (ownMac === toMac) return [code, key];
  if (key === "Meta") return [code.replace("Meta", "Control"), "Control"];
  if (key === "Control" && toMac) return [code.replace("Control", "Meta"), "Meta"];
  return [code, key];
}

/** Whether Option is only held to get a symbol, such as @ on a German Mac. */
export const isSymbol = (event: KeyboardEvent) =>
  ownMac && event.altKey && !event.metaKey && !event.ctrlKey && /^[@#[\]{}|\\~€]$/.test(event.key);

/** The key for shortcuts on this keyboard. */
export const shortcut = (event: KeyboardEvent) => (ownMac ? event.metaKey && !event.ctrlKey : event.ctrlKey && !event.metaKey) && !event.altKey;

/** Letters may be somewhere else on this keyboard, or be of another alphabet. */
export const isLetter = (event: KeyboardEvent, letter: string) =>
  /^[a-z]$/i.test(event.key) ? event.key.toLowerCase() === letter : event.code === `Key${letter.toUpperCase()}`;

/** Macs don't tell when a key is let go while Command is held. */
export const endsUnheard = (event: KeyboardEvent) => ownMac && event.metaKey && !["Meta", "Shift", "Control", "Alt"].includes(event.key);
