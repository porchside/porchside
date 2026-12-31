<script lang="ts">
  import { onMount, tick } from "svelte";
  import ArrowLeft from "@lucide/svelte/icons/arrow-left";
  import Captions from "@lucide/svelte/icons/captions";
  import Maximize from "@lucide/svelte/icons/maximize";
  import Minimize from "@lucide/svelte/icons/minimize";
  import Pause from "@lucide/svelte/icons/pause";
  import Play from "@lucide/svelte/icons/play";
  import SkipForward from "@lucide/svelte/icons/skip-forward";
  import Back from "@lucide/svelte/icons/undo-2";
  import Forward from "@lucide/svelte/icons/redo-2";
  import Volume from "@lucide/svelte/icons/volume-2";
  import Muted from "@lucide/svelte/icons/volume-x";
  import { api, ApiError, message, query, type Media } from "../lib/api";
  import { Converted } from "../lib/converted";
  import { clock } from "../lib/format";
  import { InsideTexts, likely } from "../lib/inside";
  import { finished, gather, label } from "../lib/movies";
  import { choose, convertedType, type Info, type Way } from "../lib/playback";
  import { go } from "../lib/router.svelte";

  let { id }: { id: number } = $props();
  let video: HTMLVideoElement;
  let room: HTMLDivElement;

  let item = $state<Media | null>(null);
  let next = $state<Media | null>(null);
  let info = $state<Info | null>(null);
  let way = $state<Way>("direct");
  let source = $state("");
  let time = $state(0);
  let length = $state(0);
  let paused = $state(true);
  let waiting = $state(true);
  let problem = $state("");
  let muted = $state(false);
  let volume = $state(Number(localStorage.getItem("volume") ?? 1));
  let fullscreen = $state(false);
  let menu = $state(false);
  let awake = $state(true);
  let texts = $state<{ id: number; label: string }[]>([]);
  /** The one that is shown. Those inside the file count down from -1. */
  let text = $state(0);
  let textProblem = $state(false);
  let shift = $state(0);
  let track = $state(0);
  let dragging = $state<number | null>(null);
  let goTo = 0;
  let tried = false;
  let converted: Converted | null = null;
  let inside: InsideTexts | null = null;
  /** Browsers never remove one again, so it is used for all of them. */
  let insideTrack: TextTrack | null = null;

  const shownTime = $derived(dragging ?? time);
  const subtitles = $derived(
    text > 0 ? `/api/media/${id}/subtitles/${text}?${query({ shift: Math.round(shift * 1000) })}` : "",
  );
  const languages = new Intl.DisplayNames(undefined, { type: "language" });
  function nameOf({ language, title }: { language: string | null; title: string | null }, other: string) {
    let name = "";
    try {
      if (language && language !== "und") name = languages.of(language) ?? language;
    } catch {
      // Not a language code that the browser knows.
    }
    if (!title || !name) return title || name || other;
    return title.toLowerCase().includes(name.toLowerCase()) ? title : `${name} (${title})`;
  }
  const allTexts = $derived.by(() => {
    const all = [...texts];
    for (const [place, found] of (info?.texts ?? []).entries()) {
      const name = nameOf(found, found.forced ? "Foreign parts only" : `Subtitles ${place + 1}`);
      let label = texts.some((other) => other.label === name) ? `${name}, inside the film` : name;
      for (let copy = 2; all.some((other) => other.label === label); copy++) label = `${name} ${copy}`;
      all.push({ id: -1 - found.index, label });
    }
    return all;
  });

  onMount(() => {
    void prepare();
    video.textTracks.addEventListener("addtrack", () => setTimeout(showChosen));
    const saving = setInterval(() => !paused && save(), 10_000);
    return () => {
      clearInterval(saving);
      clearTimeout(sleep);
      save();
      // Stops the download, and with it any converting on the server.
      converted?.close();
      inside?.close();
      video.removeAttribute("src");
      video.load();
    };
  });

  async function prepare() {
    try {
      const all = await api<Media[]>("GET", "/media");
      item = all.find((media) => media.id === id) ?? null;
      if (!item) throw new Error("This isn't in your library any more.");
      const show = gather(all).shows.find((found) => found.title.toLowerCase() === item!.title.toLowerCase());
      const index = show?.episodes.findIndex((episode) => episode.copies.some((copy) => copy.id === id)) ?? -1;
      next = (index >= 0 && show?.episodes[index + 1]?.copies[0]) || null;
      texts = await api("GET", `/media/${id}/subtitles`);
      info = await api<Info>("GET", `/media/${id}/info`).catch(() => null);
      length = info?.duration ?? item.duration ?? 0;
      if (localStorage.getItem("subtitles") !== "off") usualText();
      way = info ? choose(info, track, (type) => video.canPlayType(type) !== "") : "direct";
      await start(finished(item) ? 0 : (item.position ?? 0));
    } catch (error) {
      problem = message(error);
      waiting = false;
    }
  }

  async function start(at: number) {
    waiting = true;
    problem = "";
    time = goTo = at > 0.5 ? at : 0;
    converted?.close();
    converted = null;
    const direct = `/api/media/${id}/stream`;
    if (way === "direct") {
      if (source === direct) video.load();
      source = direct;
    } else {
      converted = new Converted(video, convertedType(info!, way), length, part, broken);
      source = converted.address;
      void converted.load(goTo);
    }
    await tick();
    await video.play().catch((error) => {
      // Browsers may refuse to start with sound until someone taps the page.
      if (error.name === "NotAllowedError") waiting = false;
    });
  }

  /** The converted video that contains a moment. */
  async function part(at: number) {
    const copy = way === "copy";
    const from = copy && at > 0 ? (await api<{ start: number }>("GET", `/media/${id}/start?${query({ at })}`)).start : at;
    const wanted = query({ start: from, copy, audio: track, codec: info?.video?.codec ?? "" });
    return { from, url: `/api/media/${id}/convert?${wanted}` };
  }

  function broken(error: unknown) {
    // The video element reports what it can't play by itself.
    if (video.error) return;
    if (error instanceof DOMException) return void failed();
    waiting = false;
    problem = error instanceof ApiError ? error.message : "The connection was lost.";
  }

  function loaded() {
    if (way === "direct" && Number.isFinite(video.duration)) length = video.duration;
    video.volume = volume;
    // This goes there by itself, once that part has arrived.
    if (converted) return converted.reach();
    if (goTo) video.currentTime = goTo;
    goTo = 0;
  }

  function seek(to: number) {
    time = Math.min(Math.max(0, to), Math.max(0, length - 1));
    if (video.readyState > 0) video.currentTime = time;
    else if (converted) void start(time).catch((error) => (problem = message(error)));
    else goTo = time;
  }

  function skipped() {
    goTo = 0;
    converted?.skipped();
  }

  async function failed() {
    if (!source) return;
    // Some files claim to be playable and then aren't.
    if (info?.video && way !== "convert" && !tried) {
      tried = way === "copy";
      way = way === "direct" ? "copy" : "convert";
      return start(time).catch((error) => (problem = message(error)));
    }
    waiting = false;
    problem = "This video can't be played here. The device may have gone to sleep, or the file may be damaged.";
  }

  function save() {
    if (!item || length <= 0 || time < 5) return;
    void fetch(`/api/media/${id}/progress`, {
      method: "PUT",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ position: time, duration: length }),
      keepalive: true,
    }).catch(() => {});
  }

  function ended() {
    // A converted video also ends when converting stops early.
    if (way !== "direct" && length - time > 15) return void failed();
    time = length;
    save();
    if (next) go(`/watch/${next.id}`, true);
  }

  const toggle = () => (video.paused ? void video.play() : video.pause());
  function setVolume(value: number) {
    volume = Math.min(1, Math.max(0, value));
    muted = volume === 0;
    video.volume = volume;
    localStorage.setItem("volume", String(volume));
  }
  function showText(value: number) {
    text = value;
    textProblem = false;
    inside?.close();
    inside = null;
    if (value >= 0) return;
    insideTrack ??= video.addTextTrack("subtitles", "Subtitles");
    inside = new InsideTexts(insideTrack, `/media/${id}/inside/${-1 - value}`, length, shift, (failed) => {
      textProblem = failed;
      place();
    });
    // Before the film has started, nobody knows yet which part is needed.
    if (source) inside.follow(time);
  }
  function setText(value: number) {
    showText(value);
    localStorage.setItem("subtitles", value ? "on" : "off");
  }
  /** Files next to the film were put there on purpose, so they come first. */
  function usualText() {
    const found = likely(info?.texts ?? []);
    showText(texts[0]?.id ?? (found ? -1 - found.index : 0));
  }
  function setShift(value: number) {
    shift = Math.round(value * 100) / 100;
    inside?.move(shift);
    place();
  }
  function setTrack(value: number) {
    track = value;
    if (!info) return;
    way = choose(info, track, (type) => video.canPlayType(type) !== "");
    void start(time).catch((error) => (problem = message(error)));
  }
  async function toggleFull() {
    if (document.fullscreenElement) return document.exitFullscreen();
    if (room.requestFullscreen) {
      await room.requestFullscreen();
      // Phones that are held upright turn the film, as people know it. Others refuse, which is fine.
      const { orientation } = screen as { orientation?: { lock?: (to: string) => Promise<void> } };
      if (video.videoWidth > video.videoHeight) await orientation?.lock?.("landscape").catch(() => {});
      return;
    }
    // iPhones only allow the video itself to fill the screen.
    (video as unknown as { webkitEnterFullscreen?: () => void }).webkitEnterFullscreen?.();
  }

  let sleep: ReturnType<typeof setTimeout>;
  /** Whether the finger that is on the screen brought the controls back. */
  let woken = false;
  function touch(event: PointerEvent) {
    woken = !controls && event.pointerType !== "mouse";
    wake();
  }
  /** Such a tap shouldn't also press the button that appeared under it. */
  function onlyWake(event: MouseEvent) {
    if (woken) event.stopPropagation();
    woken = false;
  }

  function wake() {
    awake = true;
    clearTimeout(sleep);
    sleep = setTimeout(() => (awake = false), 3000);
  }
  const controls = $derived(awake || paused || menu || !!problem);

  /**
   * Shows what was chosen and nothing else. Browsers have ideas of their own:
   * Safari picks from what is inside the file, and Firefox goes on with
   * subtitles that were taken away.
   */
  function showChosen() {
    const chosen = text > 0 ? video.querySelector("track")?.track : text < 0 ? insideTrack : null;
    for (const track of video.textTracks) {
      const mode = track === chosen ? "showing" : "disabled";
      if (track.mode !== mode) track.mode = mode;
    }
  }
  $effect(() => {
    void subtitles;
    showChosen();
  });

  /** Puts the words right above the controls, which would cover them otherwise. */
  function place() {
    const { clientWidth: width, clientHeight: height } = video;
    if (!width || !height) return;
    // Browsers make the letters a twentieth of the shorter side, and about half as wide.
    const letter = Math.min(width, height) / 20;
    const row = ((letter * 1.24) / height) * 100;
    for (const track of video.textTracks) {
      for (const cue of (track.cues ?? []) as Iterable<VTTCue>) {
        const rows = cue.text.split("\n").reduce((sum, line) => sum + Math.max(1, Math.ceil((line.length * letter * 0.5) / width)), 0);
        cue.snapToLines = false;
        cue.line = Math.max(0, 86 - row * rows);
      }
    }
  }

  /** So that after dragging a slider, the arrows skip through the film again. */
  function leaveSlider(event: PointerEvent) {
    const slider = event.target;
    // A moment later, because the slider still has to report where it was let go.
    if (slider instanceof HTMLInputElement) setTimeout(() => slider.blur());
  }

  function key(event: KeyboardEvent) {
    if (event.metaKey || event.ctrlKey || event.altKey) return;
    // Arrows already move a slider that was reached with the keyboard.
    if (event.key.startsWith("Arrow") && (event.target as Element).matches("input")) return;
    const actions: Record<string, () => unknown> = {
      " ": toggle, k: toggle,
      ArrowLeft: () => seek(time - 10), ArrowRight: () => seek(time + 10),
      ArrowUp: () => setVolume(volume + 0.1), ArrowDown: () => setVolume(volume - 0.1),
      f: toggleFull, m: () => (muted = !muted),
      c: () => {
        if (text) return setText(0);
        usualText();
        if (!text && allTexts.length) showText(allTexts[0].id);
        localStorage.setItem("subtitles", "on");
      },
      Escape: () => (menu = false),
    };
    const action = actions[event.key];
    // A focused button already reacts to the space bar.
    if (!action || (event.key === " " && (event.target as Element).matches("button"))) return;
    event.preventDefault();
    wake();
    action();
  }
</script>

<svelte:window onkeydown={key} onpagehide={save} onresize={place} />
<svelte:document onfullscreenchange={() => (fullscreen = !!document.fullscreenElement)} />

<div class={["room", { quiet: !controls }]} bind:this={room} onpointermove={wake} onpointerdowncapture={touch} onclickcapture={onlyWake} onpointerup={leaveSlider} role="presentation">
  <!-- svelte-ignore a11y_media_has_caption, a11y_click_events_have_key_events, a11y_no_noninteractive_element_interactions -->
  <video
    bind:this={video} bind:muted src={source || undefined} playsinline preload="auto"
    disablepictureinpicture={menu && !document.pictureInPictureElement}
    onclick={() => { if (menu) menu = false; else if (matchMedia("(pointer: fine)").matches) toggle(); }}
    ondblclick={toggleFull} onloadedmetadata={loaded} onplay={() => { paused = false; wake(); }}
    onpause={() => { paused = true; save(); }}
    ontimeupdate={() => { if (!goTo) time = video.currentTime; inside?.follow(time); }} onseeking={skipped}
    onwaiting={() => (waiting = true)} onplaying={() => { waiting = false; showChosen(); }} oncanplay={() => (waiting = false)}
    onerror={failed} onended={ended}
  >
    {#if subtitles}
      {#key subtitles}<track kind="subtitles" label="Subtitles" src={subtitles} onload={place} />{/key}
    {/if}
  </video>

  {#if waiting && !problem}<div class="spinner" role="status"><span class="sr">Loading</span></div>{/if}
  {#if problem}
    <div class="trouble" role="alert">
      <p>{problem}</p>
      <div class="row">
        <button class="button main" onclick={() => { tried = false; void start(time).catch((error) => (problem = message(error))); }}>Try again</button>
        <a class="button" href="/movies">Back to movies</a>
      </div>
    </div>
  {/if}

  <div class="top">
    <a class="icon-button" href="/movies" aria-label="Back to movies"><ArrowLeft /></a>
    <div>
      <h1>{item?.title ?? ""}</h1>
      <span class="small">{item ? label(item) || (item.year ?? "") : ""}</span>
    </div>
  </div>

  <div class="bottom">
    <div class="line">
      <span class="clock">{clock(shownTime)}</span>
      <input type="range" min="0" max={Math.max(length, 1)} step="1" value={shownTime} aria-label="Position" aria-valuetext={clock(shownTime)}
        style:--done="{(shownTime / Math.max(length, 1)) * 100}%"
        oninput={(event) => (dragging = event.currentTarget.valueAsNumber)}
        onchange={(event) => { dragging = null; seek(event.currentTarget.valueAsNumber); }} />
      <span class="clock">{clock(length)}</span>
    </div>
    <div class="buttons">
      <button class="icon-button" aria-label="Back 10 seconds" onclick={() => seek(time - 10)}><Back /></button>
      <button class="icon-button big" aria-label={paused ? "Play" : "Pause"} onclick={toggle}>{#if paused}<Play />{:else}<Pause />{/if}</button>
      <button class="icon-button" aria-label="Forward 10 seconds" onclick={() => seek(time + 10)}><Forward /></button>
      <div class="sound">
        <button class="icon-button" aria-label={muted ? "Turn sound on" : "Turn sound off"} onclick={() => (muted = !muted)}>{#if muted}<Muted />{:else}<Volume />{/if}</button>
        <input type="range" min="0" max="1" step="0.05" value={muted ? 0 : volume} aria-label="Volume" style:--done="{(muted ? 0 : volume) * 100}%"
          oninput={(event) => setVolume(event.currentTarget.valueAsNumber)} />
      </div>
      <span class="gap"></span>
      {#if next}<a class="icon-button" href="/watch/{next.id}" aria-label="Next episode"><SkipForward /></a>{/if}
      <button class={["icon-button", { lit: text !== 0 }]} aria-label="Subtitles and sound" aria-expanded={menu} onclick={() => (menu = !menu)}><Captions /></button>
      <button class="icon-button" aria-label={fullscreen ? "Leave full screen" : "Full screen"} onclick={toggleFull}>{#if fullscreen}<Minimize />{:else}<Maximize />{/if}</button>
    </div>
  </div>

  {#if menu}
    <div class="menu">
      <h2 class="small-head">Subtitles</h2>
      {#if allTexts.length}
        <button aria-pressed={!text} onclick={() => setText(0)}>Off</button>
        {#each allTexts as option (option.id)}
          <button aria-pressed={text === option.id} onclick={() => setText(option.id)}>{option.label}</button>
        {/each}
        {#if text}
          <div class="shift">
            <span>Timing</span>
            <button aria-label="Show subtitles earlier" onclick={() => setShift(shift - 0.25)}>−</button>
            <output>{shift > 0 ? "+" : ""}{shift} s</output>
            <button aria-label="Show subtitles later" onclick={() => setShift(shift + 0.25)}>+</button>
          </div>
        {/if}
        {#if textProblem}<p class="small" role="status">These couldn't be read from the file. Porchside keeps trying.</p>{/if}
      {:else}
        <p class="small">
          {info?.pictures ? "This file only has subtitles that are pictures, which can't be shown here." : "None found."}
          Put an .srt file next to the movie, with the same name, and scan the folder again.
        </p>
      {/if}
      {#if info && info.audio.length > 1}
        <h2 class="small-head">Sound</h2>
        {#each info.audio as sound, index (index)}
          <button aria-pressed={track === index} onclick={() => setTrack(index)}>{nameOf(sound, `Sound ${index + 1}`)}</button>
        {/each}
      {/if}
      {#if way === "convert"}<p class="small">This video is being converted for your browser, so the server is working harder.</p>{/if}
    </div>
  {/if}
</div>

<style>
  .room { position: fixed; inset: 0; background: #000; color: #fff; overflow: hidden; -webkit-user-select: none; user-select: none; color-scheme: dark; --accent-soft: rgb(255 255 255 / 0.16); --accent: #ffc04d; }
  .quiet { cursor: none; }
  video { width: 100%; height: 100%; }
  video::cue { background: rgb(0 0 0 / 0.55); color: #fff; font-family: "Figtree Variable", system-ui, sans-serif; }
  /* Safari on a Mac adds a dark band across the whole film. People's own caption settings still win. */
  video::-webkit-media-text-track-display-backdrop { background: none; }
  .top, .bottom { position: absolute; inset-inline: 0; transition: opacity 0.25s; }
  .quiet .top, .quiet .bottom { opacity: 0; pointer-events: none; }
  .top { top: 0; display: flex; align-items: center; gap: 0.8rem; padding: max(0.9rem, env(safe-area-inset-top)) 1.2rem 3rem; background: linear-gradient(rgb(0 0 0 / 0.7), transparent); }
  .top div { display: grid; line-height: 1.25; }
  .top h1 { font-size: 1.2rem; letter-spacing: -0.01em; }
  .bottom { bottom: 0; padding: 3.5rem 1.2rem max(0.9rem, env(safe-area-inset-bottom)); background: linear-gradient(transparent, rgb(0 0 0 / 0.78)); }
  .line { display: flex; align-items: center; gap: 0.9rem; }
  .clock { font-variant-numeric: tabular-nums; font-size: 0.92rem; min-width: 3.2rem; text-align: center; }
  .buttons { display: flex; align-items: center; gap: 0.35rem; margin-top: 0.3rem; }
  .big { width: 3.3rem; height: 3.3rem; background: #ffc04d; color: #16211d; }
  .big:hover { background: #ffd07a; }
  .big :global(svg) { fill: currentColor; width: 1.5rem; height: 1.5rem; }
  .gap { flex: 1; }
  .lit { color: #ffc04d; }
  .sound { display: flex; align-items: center; margin-left: 0.4rem; }
  .sound input { width: 6rem; }
  input[type="range"] { flex: 1; appearance: none; height: 1.6rem; background: none; cursor: pointer; margin: 0; min-width: 0; }
  input::-webkit-slider-runnable-track { height: 5px; border-radius: 3px; background: linear-gradient(to right, #ffc04d var(--done), rgb(255 255 255 / 0.3) var(--done)); }
  input::-moz-range-track { height: 5px; border-radius: 3px; background: linear-gradient(to right, #ffc04d var(--done), rgb(255 255 255 / 0.3) var(--done)); }
  input::-webkit-slider-thumb { appearance: none; width: 15px; height: 15px; margin-top: -5px; border-radius: 50%; background: #ffc04d; }
  input::-moz-range-thumb { width: 15px; height: 15px; border: 0; border-radius: 50%; background: #ffc04d; }
  .spinner { position: absolute; inset: 0; margin: auto; width: 3.4rem; height: 3.4rem; border-radius: 50%; border: 4px solid rgb(255 255 255 / 0.25); border-top-color: #ffc04d; animation: turn 0.9s linear infinite; pointer-events: none; }
  @keyframes turn { to { rotate: 1turn; } }
  .trouble { position: absolute; inset: 0; display: grid; place-content: center; justify-items: center; gap: 1.1rem; text-align: center; padding: 1.5rem; background: rgb(0 0 0 / 0.7); }
  .trouble p { max-width: 42ch; }
  /* If anything of the video shows through, Firefox's own Picture-in-Picture button takes the clicks. */
  .menu { position: absolute; right: 1.2rem; bottom: 7.4rem; width: min(17rem, calc(100vw - 2.4rem)); max-height: calc(100dvh - 11rem); overflow-y: auto; display: grid; gap: 0.15rem; padding: 0.9rem; border-radius: var(--round); background: rgb(23 33 30); }
  .menu h2 { margin: 0.2rem 0.6rem 0.4rem; }
  .menu p { padding: 0.3rem 0.6rem; color: #b9c6c0; }
  .menu > button { padding: 0.5rem 0.75rem; border-radius: 10px; }
  .menu > button:hover { background: rgb(255 255 255 / 0.1); }
  .menu > button[aria-pressed="true"] { background: #ffc04d; color: #16211d; font-weight: 600; }
  .shift { display: flex; align-items: center; gap: 0.4rem; padding: 0.5rem 0.6rem; }
  .shift span { flex: 1; }
  .shift output { min-width: 3.6rem; text-align: center; font-variant-numeric: tabular-nums; }
  .shift button { width: 2.2rem; height: 2.2rem; border-radius: 50%; text-align: center; background: rgb(255 255 255 / 0.14); font-size: 1.1rem; }
  @media (max-width: 640px) { .sound input { display: none; } .bottom, .top { padding-inline: 0.8rem; } }
</style>
