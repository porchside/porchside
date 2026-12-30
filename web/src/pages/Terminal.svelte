<script lang="ts">
  import { onMount } from "svelte";
  import { FitAddon } from "@xterm/addon-fit";
  import { Terminal } from "@xterm/xterm";
  import "@xterm/xterm/css/xterm.css";
  import ArrowLeft from "@lucide/svelte/icons/arrow-left";
  import { api, message, query, type Device } from "../lib/api";
  import { followPhoneKeyboard } from "../lib/keyboard";

  let { id }: { id: number } = $props();
  let element: HTMLDivElement;
  let name = $state("Terminal");
  let ended = $state("");
  let control = $state(false);
  /** The part of the page that is seen, in pixels from its top. */
  let seen = $state<{ top: number; height: number }>();
  let forget = () => {};
  let socket: WebSocket | undefined;
  const bytes = new TextEncoder();

  const terminal = new Terminal({
    fontFamily: '"JetBrains Mono Variable", ui-monospace, monospace',
    fontSize: matchMedia("(max-width: 640px)").matches ? 13 : 14.5,
    lineHeight: 1.2,
    cursorBlink: true,
    scrollback: 10_000,
    theme: {
      background: "#0f1715", foreground: "#e8eeea", cursor: "#ffc04d", cursorAccent: "#0f1715", selectionBackground: "#2f5a4c",
      black: "#1f2b27", red: "#ff8f7d", green: "#8fd6a8", yellow: "#ffc04d", blue: "#86b9f0", magenta: "#d7a6ea", cyan: "#7fd1b5", white: "#d5ddd8",
      brightBlack: "#6b7d75", brightRed: "#ffb3a5", brightGreen: "#b3e8c5", brightYellow: "#ffd98c", brightBlue: "#b0d2f7", brightMagenta: "#e8c8f4", brightCyan: "#aee5d1", brightWhite: "#ffffff",
    },
  });
  const fit = new FitAddon();
  terminal.loadAddon(fit);

  function send(text: string) {
    if (control && text.length === 1) {
      text = String.fromCharCode(text.toUpperCase().charCodeAt(0) & 31);
      control = false;
      forget();
    }
    if (socket?.readyState === WebSocket.OPEN) socket.send(bytes.encode(text));
  }

  function press(text: string) {
    forget();
    send(text);
  }

  /** Keyboards on phones cover the page instead of making it smaller. */
  function look() {
    const view = visualViewport;
    // Someone who has zoomed in also sees less, but wants it to stay large.
    if (view && Math.abs(view.scale - 1) < 0.01) seen = { top: view.offsetTop, height: view.height };
  }

  async function connect() {
    ended = "";
    const { cols, rows } = terminal;
    const address = `/devices/${id}/terminal?${query({ cols, rows })}`;
    let opened = false;
    socket = new WebSocket(`${location.origin.replace("http", "ws")}/api${address}`);
    socket.binaryType = "arraybuffer";
    socket.onopen = () => {
      opened = true;
      terminal.focus();
    };
    socket.onmessage = (event) => terminal.write(new Uint8Array(event.data));
    socket.onclose = async () => {
      if (opened) return void (ended = "The terminal was closed.");
      // Browsers hide why a socket failed, so ask the ordinary way.
      ended = await api("GET", address).then(
        () => "The terminal couldn't be opened.",
        (error) => (error.status === 400 || error.status === 426 ? "The terminal couldn't be opened." : message(error)),
      );
    };
  }

  onMount(() => {
    terminal.open(element);
    if (matchMedia("(pointer: coarse)").matches) {
      forget = followPhoneKeyboard(terminal, element);
      look();
      visualViewport?.addEventListener("resize", look);
      visualViewport?.addEventListener("scroll", look);
    }
    terminal.onData(send);
    terminal.onResize(({ cols, rows }) => {
      if (socket?.readyState === WebSocket.OPEN) socket.send(JSON.stringify({ cols, rows }));
    });
    const observer = new ResizeObserver(() => fit.fit());
    observer.observe(element);
    // The letters are measured, so wait until the font is there.
    void document.fonts.load('14px "JetBrains Mono Variable"').finally(() => {
      fit.fit();
      void connect();
    });
    void api<Device[]>("GET", "/devices").then((all) => (name = all.find((device) => device.id === id)?.name ?? name));
    return () => {
      observer.disconnect();
      visualViewport?.removeEventListener("resize", look);
      visualViewport?.removeEventListener("scroll", look);
      if (socket) socket.onclose = null;
      socket?.close();
      terminal.dispose();
    };
  });

  const keys: [string, string][] = [["Esc", "\x1b"], ["Tab", "\t"], ["↑", "\x1b[A"], ["↓", "\x1b[B"], ["←", "\x1b[D"], ["→", "\x1b[C"], ["|", "|"], ["/", "/"], ["~", "~"]];
</script>

<div class="screen" style:top={seen && `${seen.top}px`} style:height={seen && `${seen.height}px`}>
  <div class="bar">
    <a class="icon-button" href="/device/{id}" aria-label="Back to {name}"><ArrowLeft /></a>
    <h1>{name}</h1>
  </div>
  <div class="terminal" bind:this={element}></div>
  {#if ended}
    <div class="ended" role="alert">
      <p>{ended}</p>
      <button class="button main" onclick={() => { terminal.reset(); void connect(); }}>Open again</button>
    </div>
  {/if}
  <div class="keys">
    <button class={{ held: control }} aria-pressed={control} onpointerdown={(event) => event.preventDefault()} onclick={() => (control = !control)}>Ctrl</button>
    {#each keys as [label, text] (label)}
      <button onpointerdown={(event) => event.preventDefault()} onclick={() => press(text)}>{label}</button>
    {/each}
  </div>
</div>

<style>
  .screen { position: fixed; inset: 0 0 auto; height: 100dvh; display: grid; grid-template-rows: auto minmax(0, 1fr) auto; background: #0f1715; color: #e8eeea; }
  .bar { display: flex; align-items: center; gap: 0.5rem; padding: 0.35rem 0.7rem; background: #17211e; }
  .bar .icon-button:hover { background: #2b3934; }
  .bar h1 { font-size: 1.05rem; letter-spacing: 0; }
  .terminal { min-width: 0; overflow: hidden; }
  /* Only space on this element is left out when the size in letters is worked out. */
  .terminal :global(.xterm) { padding: 0.6rem 0 0.4rem 0.9rem; }
  .terminal :global(.xterm-viewport) { background: none; }
  .ended { position: fixed; inset: auto 0 2.5rem; display: grid; justify-items: center; gap: 0.7rem; margin: auto; width: fit-content; padding: 1.1rem 1.6rem; border-radius: var(--round); background: #1f2b27; border: 1px solid #2b3934; }
  .keys { display: none; gap: 0.35rem; overflow-x: auto; padding: 0.45rem 0.6rem calc(0.45rem + env(safe-area-inset-bottom)); background: #17211e; }
  .keys button { min-width: 2.8rem; min-height: 2.5rem; text-align: center; border-radius: 9px; background: #2b3934; font-family: var(--mono); font-size: 0.9rem; }
  .keys .held { background: #ffc04d; color: #0f1715; }
  @media (pointer: coarse) { .keys { display: flex; } }
</style>
