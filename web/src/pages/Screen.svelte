<script lang="ts">
  import { onMount, tick } from "svelte";
  import ArrowLeft from "@lucide/svelte/icons/arrow-left";
  import Keyboard from "@lucide/svelte/icons/keyboard";
  import Maximize from "@lucide/svelte/icons/maximize";
  import MousePointer from "@lucide/svelte/icons/mouse-pointer-2";
  import { api, message, type Device } from "../lib/api";
  import { followFingers } from "../lib/fingers";
  import { changesField, followField } from "../lib/keyboard";
  import { toast } from "../lib/session.svelte";
  import { endsUnheard, isLetter, isSymbol, RemoteScreen, shortcut, translate, type Pointer, type Way, type Ways } from "../lib/screen";

  let { id }: { id: number } = $props();
  let device = $state<Device>();
  let ways = $state<Ways>();
  let way = $state<Way>();
  let form = $state({ username: "", password: "" });
  let problem = $state("");
  let stage = $state<"looking" | "asking" | "opening" | "open" | "ended">("looking");
  let screen: RemoteScreen | undefined;
  let left = false;
  /** What was typed on a phone isn't what stands before the cursor any more. */
  let forget = () => {};
  let whole: HTMLElement;
  let area: HTMLElement;
  let canvas: HTMLCanvasElement;
  let field: HTMLTextAreaElement;
  let size = $state({ width: 0, height: 0 });
  let room = $state({ width: 0, height: 0 });
  /** The part of the page that is seen, because keyboards on phones cover some. */
  let seen = $state<{ top: number; height: number }>();
  let zoom = $state({ by: 1, x: 0, y: 0 });
  let pointer = $state<Pointer>();
  let place = $state({ x: 0, y: 0 });
  let touchpad = $state(false);
  let held = $state<Record<string, boolean>>({});

  const fingers = matchMedia("(pointer: coarse)").matches;
  const name = $derived(device?.name ?? "the device");
  const scale = $derived(size.width ? Math.min(room.width / size.width, room.height / size.height) : 1);
  const cursor = $derived.by(() => {
    if (!pointer) return "default";
    return pointer.picture ? `url(data:image/png;base64,${pointer.picture}) ${pointer.x} ${pointer.y}, default` : "none";
  });

  async function look() {
    [stage, problem] = ["looking", ""];
    try {
      const [devices, found] = await Promise.all([api<Device[]>("GET", "/devices"), api<Ways>("GET", `/devices/${id}/screen`)]);
      if (left) return;
      device = devices.find((item) => item.id === id);
      ways = found;
      form.username ||= found.username;
      way = found.ways[0];
      if (way?.needs === "nothing" && found.ways.length === 1) return void open();
    } catch (error) {
      problem = message(error);
    }
    stage = "asking";
  }

  /** Something wide enough for a computer, in the shape of this window. */
  function bestSize() {
    const shape = Math.min(Math.max(room.width / room.height, 1.25), 2.3);
    const height = Math.max(Math.min(room.height, room.width / shape), 720);
    return { width: Math.round(height * shape), height: Math.round(height) };
  }

  function open(event?: SubmitEvent) {
    event?.preventDefault();
    if (!way) return;
    [stage, problem, pointer, held] = ["opening", "", undefined, {}];
    zoom = { by: 1, x: 0, y: 0 };
    forget();
    screen?.close();
    screen = new RemoteScreen(id, way, { ...form, ...bestSize() }, canvas, {
      size(width, height) {
        size = { width, height };
        place = { x: width / 2, y: height / 2 };
        if (stage === "open") return;
        stage = "open";
        form.password = "";
        void tick().then(() => fingers || canvas.focus());
      },
      pointer: (now) => (pointer = now),
      // Browsers may not allow this, and then it only stays on the device.
      copied: (text) => void navigator.clipboard?.writeText(text).catch(() => {}),
      ended(error, signIn) {
        [problem, stage] = [error, signIn ? "asking" : "ended"];
        form.password = "";
        if (document.fullscreenElement) void document.exitFullscreen();
      },
    });
  }

  function find(x: number, y: number) {
    const box = canvas.getBoundingClientRect();
    return { x: ((x - box.left) / box.width) * size.width, y: ((y - box.top) / box.height) * size.height };
  }

  function point(x: number, y: number, buttons = 0) {
    if (buttons) forget();
    place = { x: Math.min(Math.max(x, 0), size.width - 1), y: Math.min(Math.max(y, 0), size.height - 1) };
    screen?.point(place.x, place.y, buttons);
  }

  // Browsers count the buttons as left, right, middle.
  const buttons = (event: PointerEvent) => (event.buttons & 1) | ((event.buttons & 4) >> 1) | ((event.buttons & 2) << 1);
  function mouse(event: PointerEvent) {
    if (event.pointerType === "touch") return;
    if (event.type === "pointerdown") {
      canvas.setPointerCapture(event.pointerId);
      canvas.focus();
    }
    event.preventDefault();
    const { x, y } = find(event.clientX, event.clientY);
    point(x, y, buttons(event));
  }

  let turned = { x: 0, y: 0 };
  function wheel(event: WheelEvent) {
    event.preventDefault();
    const [line, step] = [event.deltaMode === 1 ? 20 : 1, 60];
    turned = { x: turned.x + event.deltaX * line, y: turned.y + event.deltaY * line };
    const steps = { x: Math.trunc(turned.x / step), y: Math.trunc(turned.y / step) };
    turned = { x: turned.x - steps.x * step, y: turned.y - steps.y * step };
    screen?.wheel(steps.x, steps.y);
  }

  let pasting: ReturnType<typeof setTimeout> | undefined;
  function key(event: KeyboardEvent) {
    if (stage !== "open" || event.key === "F11" || changesField(event)) return;
    const down = event.type === "keydown";
    const pastes = down && shortcut(event) && isLetter(event, "v");
    // The browser only hands over what was copied if it may do its part.
    if (!pastes) event.preventDefault();
    const [code, letter] = translate(event, device?.os ?? "");
    if (!down) return screen?.key(code, letter, false);
    if (pastes) {
      clearTimeout(pasting);
      pasting = setTimeout(() => screen?.press(["KeyV", "v"]), 200);
      return;
    }
    if (isSymbol(event)) {
      screen?.letGo();
      return screen?.type(letter);
    }
    screen?.key(code, letter, true);
    if (endsUnheard(event)) screen?.key(code, letter, false);
  }

  function paste(event: ClipboardEvent) {
    if (stage !== "open" || !screen) return;
    event.preventDefault();
    clearTimeout(pasting);
    const text = event.clipboardData?.getData("text/plain");
    if (text && !screen.copy(text)) return toast(`This is too much text for ${name}. Send it as a file instead.`, true);
    // The key that begins this shortcut is only held if it was pressed on the canvas.
    const first = names[device?.os === "macos" ? "Cmd" : "Ctrl"];
    screen.press(...(screen.holds(first[1]) ? [] : [first]), ["KeyV", "v"]);
    release();
    forget();
  }

  function limited(by: number, x: number, y: number) {
    by = Math.min(Math.max(by, 1), 6);
    const most = {
      x: Math.max(0, (size.width * scale * by - room.width) / 2),
      y: Math.max(0, (size.height * scale * by - room.height) / 2),
    };
    return { by, x: Math.min(Math.max(x, -most.x), most.x), y: Math.min(Math.max(y, -most.y), most.y) };
  }

  /** Keeps the pointer in view while the screen is larger than the window. */
  function follow() {
    const [box, edge] = [area.getBoundingClientRect(), 40];
    const at = {
      x: box.width / 2 + zoom.x + (place.x - size.width / 2) * scale * zoom.by,
      y: box.height / 2 + zoom.y + (place.y - size.height / 2) * scale * zoom.by,
    };
    const off = (at: number, most: number) => (at < edge ? edge - at : at > most - edge ? most - edge - at : 0);
    zoom = limited(zoom.by, zoom.x + off(at.x, box.width), zoom.y + off(at.y, box.height));
  }

  const names: Record<string, [string, string]> = { Ctrl: ["ControlLeft", "Control"], Alt: ["AltLeft", "Alt"], Win: ["MetaLeft", "Meta"], Cmd: ["MetaLeft", "Meta"] };
  const extra: [string, string, string][] = [
    ["Esc", "Escape", "Escape"], ["Tab", "Tab", "Tab"], ["Del", "Delete", "Delete"],
    ["↑", "ArrowUp", "ArrowUp"], ["↓", "ArrowDown", "ArrowDown"], ["←", "ArrowLeft", "ArrowLeft"], ["→", "ArrowRight", "ArrowRight"],
  ];
  const holds = $derived(["Ctrl", "Alt", device?.os === "macos" ? "Cmd" : "Win"]);

  function hold(label: string) {
    held[label] = !held[label];
    screen?.key(...names[label], held[label]);
  }
  function letGo() {
    screen?.letGo();
    held = {};
  }
  function release() {
    for (const label of Object.keys(held)) if (held[label]) hold(label);
  }

  function typed(removed: number, added: string) {
    for (let count = 0; count < removed; count++) screen?.press(["Backspace", "Backspace"]);
    if (!added) return;
    // With Ctrl or the like, it is a shortcut and not a letter.
    if (Object.values(held).some(Boolean) && /^[a-z0-9]$/i.test(added)) {
      const letter = added.toLowerCase();
      screen?.press([/\d/.test(letter) ? `Digit${letter}` : `Key${letter.toUpperCase()}`, letter]);
      release();
      forget();
    } else screen?.type(added);
  }

  async function fill() {
    await whole.requestFullscreen();
    // Only some browsers can also pass on keys such as Escape.
    const { keyboard } = navigator as Navigator & { keyboard?: { lock: () => Promise<void> } };
    await keyboard?.lock?.().catch(() => {});
    canvas.focus();
  }

  onMount(() => {
    const measure = () => (room = { width: area.clientWidth, height: area.clientHeight });
    const observer = new ResizeObserver(measure);
    observer.observe(area);
    measure();
    const view = visualViewport;
    const covered = () => {
      if (view && Math.abs(view.scale - 1) < 0.01) seen = { top: view.offsetTop, height: view.height };
    };
    if (fingers) {
      covered();
      view?.addEventListener("resize", covered);
      view?.addEventListener("scroll", covered);
    }
    // Svelte listens in a way that can't stop the page from moving.
    canvas.addEventListener("wheel", wheel, { passive: false });
    forget = followField(field, field.parentElement!, typed);
    const done = followFingers(area, {
      touchpad: () => touchpad,
      find,
      point,
      move(x, y, buttons) {
        // Slow movements are exact, and fast ones get far.
        const faster = Math.min(2.5, 1 + Math.hypot(x, y) / 14) / (scale * zoom.by);
        point(place.x + x * faster, place.y + y * faster, buttons);
        follow();
      },
      pointer: () => place,
      wheel: (x, y) => screen?.wheel(x, y),
      zoom(by, x, y, moved) {
        const box = area.getBoundingClientRect();
        const from = { x: x - box.left - box.width / 2, y: y - box.top - box.height / 2 };
        zoom = limited(zoom.by * by, from.x - (from.x - zoom.x) * by + moved.x, from.y - (from.y - zoom.y) * by + moved.y);
      },
    });
    void look();
    return () => {
      left = true;
      observer.disconnect();
      view?.removeEventListener("resize", covered);
      view?.removeEventListener("scroll", covered);
      clearTimeout(pasting);
      done();
      screen?.close();
    };
  });
</script>

<svelte:window onblur={letGo} />
<svelte:document onpaste={paste} />

<div class="screen" bind:this={whole} style:top={seen && `${seen.top}px`} style:height={seen && `${seen.height}px`}>
  <div class="bar">
    <a class="icon-button" href="/device/{id}" aria-label="Back to {name}"><ArrowLeft /></a>
    <h1>{device?.name ?? "Screen"}</h1>
    {#if stage === "open"}
      {#if device?.os === "windows"}
        <button class="word" onclick={() => screen?.press(["ControlLeft", "Control"], ["AltLeft", "Alt"], ["Delete", "Delete"])}>Ctrl Alt Del</button>
      {/if}
      {#if fingers}
        <button class={["icon-button", { on: touchpad }]} aria-pressed={touchpad} aria-label="Move the pointer like on a touchpad" onclick={() => (touchpad = !touchpad)}><MousePointer /></button>
        <button class="icon-button" aria-label="Keyboard" onpointerdown={(event) => event.preventDefault()} onclick={() => (document.activeElement === field ? field.blur() : field.focus())}><Keyboard /></button>
      {/if}
      {#if document.fullscreenEnabled}
        <button class="icon-button" aria-label="Fill the whole screen" onclick={fill}><Maximize /></button>
      {/if}
    {/if}
  </div>

  <div class="area" bind:this={area}>
    <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
    <canvas
      bind:this={canvas} tabindex="0" aria-label="The screen of {name}" class={{ gone: stage !== "open" }}
      style:width="{size.width * scale}px" style:height="{size.height * scale}px" style:cursor
      style:transform="translate({zoom.x}px, {zoom.y}px) scale({zoom.by})"
      onpointerdown={mouse} onpointermove={mouse} onpointerup={mouse} oncontextmenu={(event) => event.preventDefault()}
      onkeydown={key} onkeyup={key} onblur={letGo}
    ></canvas>
    {#if stage === "open" && touchpad}
      <div class="pointer" style:transform="translate({zoom.x + (place.x - size.width / 2) * scale * zoom.by}px, {zoom.y + (place.y - size.height / 2) * scale * zoom.by}px)">
        <svg viewBox="0 0 24 24" width="24" height="24"><path d="M3 2l7.5 19 2.6-7.9L21 10.5z" fill="#111" stroke="#fff" stroke-width="1.6" stroke-linejoin="round" /></svg>
      </div>
    {/if}

    {#if stage === "looking" || stage === "opening"}
      <p class="wait" role="status">{stage === "looking" ? "Looking for the screen" : `Opening the screen of ${name}`}</p>
    {:else if stage === "ended"}
      <div class="card" role="alert">
        <p>{problem}</p>
        <button class="button main" onclick={look}>Open again</button>
      </div>
    {:else if stage === "asking" && way}
      <form class="card form" onsubmit={open}>
        <h2>Sign in to {name}</h2>
        {#if problem}<p class="problem" role="alert">{problem}</p>{/if}
        {#if ways!.ways.length > 1}
          <label class="field">
            <span>Which screen</span>
            <select class="input" bind:value={way}>
              {#each ways!.ways as one (one.port)}
                <option value={one}>{one.kind === "rdp" ? "Remote desktop (RDP)" : `Screen sharing (VNC${one.port === 5900 ? "" : `, ${one.port}`})`}</option>
              {/each}
            </select>
          </label>
        {/if}
        {#if way.needs === "account"}
          <p class="muted">With the name and password that you use on {name} itself.</p>
          <label class="field"><span>Name on {name}</span><input class="input" bind:value={form.username} required autocapitalize="none" autocomplete="username" spellcheck="false" /></label>
        {:else if way.needs === "password"}
          <p class="muted">With the password that was chosen for sharing the screen of {name}.</p>
        {/if}
        {#if way.needs !== "nothing"}
          <label class="field"><span>Password</span><input class="input" type="password" bind:value={form.password} required autocomplete="current-password" /></label>
          <p class="small muted">Porchside passes it on and doesn't keep it.</p>
        {/if}
        <button class="button main">Show the screen</button>
      </form>
    {:else if stage === "asking"}
      <div class="card">
        {#if problem}
          <p class="problem" role="alert">{problem}</p>
        {:else if ways?.blocked}
          <h2>{name} doesn't pass its screen on</h2>
          <p>Its SSH server is set up to not pass anything on. Open the file sshd_config on it, change the line with <code>AllowTcpForwarding</code> to <code>AllowTcpForwarding local</code>, and restart the SSH server.</p>
        {:else}
          <h2>Turn on screen sharing on {name}</h2>
          {#if device?.os === "macos"}
            <p>On the Mac, open System Settings, General and then Sharing. Turn on Screen Sharing there.</p>
          {:else if device?.os === "windows"}
            <p>On the PC, open Settings, System and then Remote Desktop, and turn it on.</p>
            <p>Windows Home doesn't have this. Install a VNC server there instead, such as TightVNC, and let it accept connections from the PC itself.</p>
          {:else}
            <p>With GNOME, open Settings, System and then Remote Desktop. With KDE Plasma 6.7 or newer, look for Remote Desktop in System Settings.</p>
            <p>Anything else works with a VNC server on port 5900, such as x11vnc, wayvnc or TigerVNC.</p>
          {/if}
          <p class="small muted">Nothing has to be opened in a firewall, because Porchside goes through SSH.</p>
        {/if}
        <button class="button main" onclick={look}>Look again</button>
      </div>
    {/if}
  </div>

  <div class={["keys", { gone: stage !== "open" }]}>
    <!-- Phones only show their keyboard for something that can be typed into. -->
    <textarea bind:this={field} class="sr" aria-label="Type on {name}" tabindex="-1" autocapitalize="none" autocomplete="off" spellcheck="false"
      onkeydown={(event) => {
        if (changesField(event) || event.key !== "Backspace" || field.value) return;
        event.preventDefault();
        screen?.press(["Backspace", "Backspace"]);
      }}></textarea>
    {#each holds as label (label)}
      <button class={{ held: held[label] }} aria-pressed={!!held[label]} onpointerdown={(event) => event.preventDefault()} onclick={() => hold(label)}>{label}</button>
    {/each}
    {#each extra as [label, code, letter] (label)}
      <button onpointerdown={(event) => event.preventDefault()} onclick={() => { screen?.press([code, letter]); release(); forget(); }}>{label}</button>
    {/each}
  </div>
</div>

<style>
  .screen { position: fixed; inset: 0 0 auto; height: 100dvh; display: grid; grid-template-rows: auto minmax(0, 1fr) auto; background: #0b110f; color: #e8eeea; }
  .screen:fullscreen .bar { display: none; }
  .bar { display: flex; align-items: center; gap: 0.35rem; padding: 0.35rem 0.7rem; background: #17211e; }
  .bar .icon-button:hover, .word:hover { background: #2b3934; }
  .bar .on, .bar .on:hover { background: #ffc04d; color: #0f1715; }
  .bar h1 { flex: 1; min-width: 0; font-size: 1.05rem; letter-spacing: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .word { min-height: 2.4rem; padding: 0 0.8rem; border-radius: 999px; font-size: 0.88rem; font-weight: 560; white-space: nowrap; }
  .area { position: relative; display: grid; place-items: center; overflow: hidden; touch-action: none; user-select: none; -webkit-user-select: none; -webkit-touch-callout: none; }
  .area > * { grid-area: 1 / 1; }
  canvas { max-width: none; outline: none; touch-action: none; }
  .gone { visibility: hidden; }
  .pointer { width: 0; height: 0; pointer-events: none; }
  .pointer svg { filter: drop-shadow(0 1px 2px rgb(0 0 0 / 0.5)); margin: -2px 0 0 -3px; }
  .wait { color: #9aaba3; }
  .wait::after { content: ""; display: block; width: 1.6rem; height: 1.6rem; margin: 1rem auto 0; border-radius: 50%; border: 3px solid #2b3934; border-top-color: #7fd1b5; animation: turn 0.9s linear infinite; }
  @keyframes turn { to { transform: rotate(1turn); } }
  .card { display: grid; gap: 1rem; width: min(100% - 2rem, 27rem); max-height: calc(100% - 1.5rem); overflow-y: auto; padding: 1.5rem; border-radius: 22px; background: var(--surface); border: 1px solid var(--line); color: var(--ink); touch-action: auto; user-select: text; -webkit-user-select: text; }
  .card .button { justify-self: start; }
  .keys { display: none; gap: 0.35rem; overflow-x: auto; padding: 0.45rem 0.6rem calc(0.45rem + env(safe-area-inset-bottom)); background: #17211e; }
  .keys button { min-width: 2.8rem; min-height: 2.5rem; text-align: center; border-radius: 9px; background: #2b3934; font-family: var(--mono); font-size: 0.9rem; }
  .keys .held { background: #ffc04d; color: #0f1715; }
  @media (pointer: coarse) { .keys:not(.gone) { display: flex; } }
</style>
