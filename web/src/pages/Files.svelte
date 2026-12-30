<script lang="ts">
  import ArrowLeft from "@lucide/svelte/icons/arrow-left";
  import Check from "@lucide/svelte/icons/check";
  import Download from "@lucide/svelte/icons/download";
  import FolderPlus from "@lucide/svelte/icons/folder-plus";
  import FolderUp from "@lucide/svelte/icons/folder-up";
  import LayoutGrid from "@lucide/svelte/icons/layout-grid";
  import List from "@lucide/svelte/icons/list";
  import Pencil from "@lucide/svelte/icons/pencil";
  import Send from "@lucide/svelte/icons/send";
  import Trash from "@lucide/svelte/icons/trash-2";
  import Upload from "@lucide/svelte/icons/upload";
  import X from "@lucide/svelte/icons/x";
  import { api, message, query, type Device, type Entry, type Listing } from "../lib/api";
  import { date, join, kindOf, nameOf, size } from "../lib/format";
  import { chosen as parcelsOf, dropped, type Parcel } from "../lib/parcels";
  import { go, route } from "../lib/router.svelte";
  import { toast } from "../lib/session.svelte";
  import { copy, upload } from "../lib/transfers.svelte";
  import Confirm from "../parts/Confirm.svelte";
  import Dialog from "../parts/Dialog.svelte";
  import FileIcon from "../parts/FileIcon.svelte";
  import FolderPicker from "../parts/FolderPicker.svelte";

  /** Porchside doesn't take addresses that are any longer. */
  const LONGEST_ADDRESS = 60_000;

  let { id }: { id: number } = $props();
  let devices = $state<Device[]>([]);
  let listing = $state<Listing | null>(null);
  let loading = $state(true);
  let problem = $state("");
  let view = $state(localStorage.getItem("files-view") === "list" ? "list" : "grid");
  let chosen = $state<string[]>([]);
  let dialog = $state<"" | "folder" | "rename" | "send" | "delete">("");
  let text = $state("");
  let busy = $state(false);
  let formProblem = $state("");
  let preview = $state<Entry | null>(null);
  let previewText = $state("");
  let dragging = $state(false);
  let to = $state(0);
  let toFolder = $state("");
  let picker = $state<HTMLInputElement | null>(null);
  let folderPicker = $state<HTMLInputElement | null>(null);

  const device = $derived(devices.find((item) => item.id === id));
  const wanted = $derived(route.query.get("path") ?? "");
  api<Device[]>("GET", "/devices").then((all) => (devices = all)).catch(() => {});

  async function load(path: string, quiet = false) {
    if (!quiet) {
      loading = true;
      chosen = [];
    }
    try {
      const found = await api<Listing>("GET", `/devices/${id}/files?${query({ path })}`);
      // Someone may have opened another folder while this one was loading.
      if (path !== wanted) return;
      listing = found;
      problem = "";
      chosen = chosen.filter((name) => found.entries.some((entry) => entry.name === name));
    } catch (error) {
      if (path === wanted) problem = message(error);
    }
    loading = false;
  }
  $effect(() => void load(wanted));
  const refresh = () => void load(wanted, true);

  const here = (path: string) => `/device/${id}/files?${query({ path })}`;
  const full = (entry: Entry) => join(listing!.path, entry.name);
  const url = (path: string, show = false) => `/api/devices/${id}/download?${query({ path, show })}`;
  const crumbs = $derived.by(() => {
    if (!listing) return [];
    const parts = listing.path.split("/").filter(Boolean);
    return parts.map((name, index) => ({ name, path: `/${parts.slice(0, index + 1).join("/")}` }));
  });
  const picked = $derived(listing?.entries.filter((entry) => chosen.includes(entry.name)) ?? []);

  function setView(value: string) {
    view = value;
    localStorage.setItem("files-view", value);
  }

  function open(entry: Entry) {
    if (chosen.length) return toggle(entry);
    if (entry.folder) return go(here(full(entry)));
    preview = entry;
    previewText = "";
    if (kindOf(entry.name) === "text") {
      fetch(url(full(entry)), { headers: { Range: "bytes=0-199999" } })
        .then((response) => (response.ok ? response.text() : entry.size ? Promise.reject() : ""))
        .then((content) => (previewText = content || "This file is empty."))
        .catch(() => (previewText = "This file couldn't be opened."));
    }
  }

  function toggle(entry: Entry) {
    chosen = chosen.includes(entry.name) ? chosen.filter((name) => name !== entry.name) : [...chosen, entry.name];
  }

  /** One file as it is, and anything else as one ZIP file. */
  function save(entries: Entry[]) {
    const names = entries.map((entry) => entry.name).join("/");
    const link = document.createElement("a");
    const single = entries.length === 1 && !entries[0].folder;
    link.href = single ? url(full(entries[0])) : `/api/devices/${id}/archive?${query({ folder: listing!.path, names })}`;
    if (link.href.length > LONGEST_ADDRESS) return toast("That's too many at once. Download the folder they're in instead.", true);
    link.download = single ? entries[0].name : "";
    link.click();
  }

  function start(which: typeof dialog) {
    formProblem = "";
    text = which === "rename" ? picked[0].name : "";
    dialog = which;
  }

  async function submit(event: SubmitEvent) {
    event.preventDefault();
    busy = true;
    formProblem = "";
    try {
      if (dialog === "folder") await api("POST", `/devices/${id}/folder`, { path: join(listing!.path, text) });
      if (dialog === "rename") await api("POST", `/devices/${id}/rename`, { from: full(picked[0]), to: join(listing!.path, text) });
      if (dialog === "send") {
        await copy(id, picked.map(full), to, toFolder, refresh);
        chosen = [];
      }
      dialog = "";
      refresh();
    } catch (error) {
      formProblem = message(error);
    }
    busy = false;
  }

  const sendHere = (parcels: Parcel[]) => upload(device!, listing!.path, parcels, refresh);

  function sendPicked(event: Event & { currentTarget: HTMLInputElement }) {
    sendHere(parcelsOf([...(event.currentTarget.files ?? [])]));
    // So that the same files can be chosen again.
    event.currentTarget.value = "";
  }

  async function drop(event: DragEvent) {
    event.preventDefault();
    dragging = false;
    if (listing?.writable && device) await dropped(event).then(sendHere, () => toast("That couldn't be read.", true));
    else toast("You can't send files here.", true);
  }
</script>

<svelte:window
  ondragover={(event) => { event.preventDefault(); dragging = true; }}
  ondragleave={(event) => { if (!event.relatedTarget) dragging = false; }}
  ondrop={drop}
  onkeydown={(event) => { if (event.key === "Escape" && !dialog && !preview) chosen = []; }}
/>

<h1 class="sr">Files on {device?.name ?? "this device"}</h1>
<div class="page-head">
  <div class="title">
    <a class="back muted" href="/device/{id}"><ArrowLeft /> {device?.name ?? "Device"}</a>
    <nav aria-label="Folders">
      <a href={here("/")}>All</a>
      {#each crumbs as crumb, index (crumb.path)}
        <span class="muted" aria-hidden="true">/</span>
        <a href={here(crumb.path)} aria-current={index === crumbs.length - 1 ? "page" : undefined}>{crumb.name}</a>
      {/each}
    </nav>
  </div>
  <div class="row">
    <div class="views" role="group" aria-label="View">
      <button class="icon-button" aria-label="Grid" aria-pressed={view === "grid"} onclick={() => setView("grid")}><LayoutGrid /></button>
      <button class="icon-button" aria-label="List" aria-pressed={view === "list"} onclick={() => setView("list")}><List /></button>
    </div>
    {#if listing?.writable}
      <button class="button" onclick={() => start("folder")}><FolderPlus /> New folder</button>
      <button class="button" onclick={() => folderPicker?.click()}><FolderUp /> Send a folder</button>
      <button class="button main" onclick={() => picker?.click()}><Upload /> Send files here</button>
      <input class="sr" type="file" multiple bind:this={picker} tabindex="-1" aria-hidden="true" onchange={sendPicked} />
      <input class="sr" type="file" webkitdirectory bind:this={folderPicker} tabindex="-1" aria-hidden="true" onchange={sendPicked} />
    {/if}
  </div>
</div>

{#if problem}
  <p class="problem" role="alert">{problem}</p>
{:else if listing}
  <ul class={[view, { loading }]} aria-busy={loading}>
    {#each listing.entries as entry (entry.name)}
      {const selected = $derived(chosen.includes(entry.name))}
      <li class={{ selected, "hidden-file": entry.name.startsWith(".") }}>
        <button class="entry" onclick={() => open(entry)} title={entry.name}>
          <span class="look">
            {#if kindOf(entry.name) === "image" && entry.size < 4_000_000 && !/heic$/i.test(entry.name)}
              <img src={url(full(entry), true)} alt="" loading="lazy" decoding="async" />
            {:else}
              <FileIcon name={entry.name} folder={entry.folder} />
            {/if}
          </span>
          <span class="name">{entry.name}</span>
          <span class="muted small info">{entry.folder ? "" : size(entry.size)}</span>
          <span class="muted small when">{date(entry.modified)}</span>
        </button>
        <button class="pick" aria-label="Select {entry.name}" aria-pressed={selected} onclick={() => toggle(entry)}><Check /></button>
      </li>
    {:else}
      <li class="nothing">
        <div class="empty">
          <h2>This folder is empty</h2>
          {#if listing.writable}<p>Drop files or folders here, or choose “Send files here”.</p>{/if}
        </div>
      </li>
    {/each}
  </ul>
{/if}

{#if picked.length}
  <div class="bar" role="toolbar" aria-label="Selected files">
    <button class="icon-button" aria-label="Clear selection" onclick={() => (chosen = [])}><X /></button>
    <strong>{picked.length} selected</strong>
    <button class="button quiet" onclick={() => save(picked)}><Download /> <span>Download</span></button>
    <button class="button quiet" onclick={() => { to = 0; start("send"); }}><Send /> <span>Send to a device</span></button>
    {#if listing?.writable}
      {#if picked.length === 1}<button class="button quiet" onclick={() => start("rename")}><Pencil /> <span>Rename</span></button>{/if}
      <button class="button quiet danger" onclick={() => start("delete")}><Trash /> <span>Delete</span></button>
    {/if}
  </div>
{/if}

{#if dragging && listing?.writable}
  <div class="drop"><p>Drop to send to “{nameOf(listing.path)}”</p></div>
{/if}

{#if dialog === "folder" || dialog === "rename"}
  <Dialog title={dialog === "folder" ? "New folder" : `Rename ${picked[0]?.name ?? ""}`} onclose={() => (dialog = "")}>
    <form class="form" onsubmit={submit}>
      <label class="field"><span>Name</span><input class="input" bind:value={text} required autocomplete="off" spellcheck="false" /></label>
      {#if formProblem}<p class="problem" role="alert">{formProblem}</p>{/if}
      <button class="button main" disabled={busy}>{dialog === "folder" ? "Create folder" : "Rename"}</button>
    </form>
  </Dialog>
{:else if dialog === "send"}
  <Dialog title="Send {picked.length === 1 ? picked[0].name : `${picked.length} items`}" wide onclose={() => (dialog = "")}>
    <form class="form" onsubmit={submit}>
      <fieldset>
        <legend>To</legend>
        {#each devices.filter((item) => item.access.files === "write") as item (item.id)}
          <label class={{ here: to === item.id, off: !item.online }}>
            <input class="sr" type="radio" name="to" value={item.id} bind:group={to} disabled={!item.online} />
            {item.name}{item.online ? "" : " (off)"}
          </label>
        {/each}
      </fieldset>
      {#if to}<FolderPicker device={to} bind:path={toFolder} />{/if}
      {#if formProblem}<p class="problem" role="alert">{formProblem}</p>{/if}
      <button class="button main" disabled={busy || !to || !toFolder}>{toFolder && to ? `Send to ${nameOf(toFolder)}` : "Send"}</button>
    </form>
  </Dialog>
{:else if dialog === "delete"}
  <Confirm title="Delete {picked.length === 1 ? picked[0].name : `${picked.length} items`}?" action="Delete" onclose={() => (dialog = "")}
    text="This deletes {picked.some((entry) => entry.folder) ? 'everything inside as well, and ' : ''}straight away. It doesn't go to the device's recycle bin."
    run={async () => {
      try {
        for (const entry of picked) await api("DELETE", `/devices/${id}/files?${query({ path: full(entry) })}`);
      } finally {
        refresh();
      }
    }} />
{/if}

{#if preview}
  {const path = $derived(full(preview))}
  {const kind = $derived(kindOf(preview.name))}
  <Dialog title={preview.name} wide onclose={() => (preview = null)}>
    {#if kind === "image"}
      <img class="big" src={url(path, true)} alt={preview.name} />
    {:else if kind === "video"}
      <!-- svelte-ignore a11y_media_has_caption -->
      <video class="big" src={url(path, true)} controls></video>
    {:else if kind === "audio"}
      <audio src={url(path, true)} controls></audio>
    {:else if kind === "text"}
      <pre>{previewText || "Opening…"}</pre>
    {:else}
      <div class="plain"><FileIcon name={preview.name} folder={false} /></div>
    {/if}
    <div class="row spread">
      <span class="muted">{size(preview.size)}, {date(preview.modified)}</span>
      <a class="button main" href={url(path)} download={preview.name}><Download /> Download</a>
    </div>
  </Dialog>
{/if}

<style>
  .title { display: grid; gap: 0.35rem; min-width: 0; }
  .back { display: inline-flex; align-items: center; gap: 0.4rem; justify-self: start; font-weight: 560; }
  .back :global(svg) { width: 1.1rem; }
  nav { display: flex; flex-wrap: wrap; gap: 0.1rem 0.45rem; font: 620 1.3rem/1.35 var(--heading); letter-spacing: -0.015em; }
  nav a { color: var(--muted); overflow-wrap: anywhere; }
  nav a:hover, nav a[aria-current] { color: var(--ink); }
  .views { display: flex; border: 1px solid var(--line); border-radius: 999px; background: var(--surface); }
  .views button { color: var(--muted); }
  .views button[aria-pressed="true"] { color: var(--accent); background: var(--accent-soft); }

  ul { list-style: none; margin: 0; padding: 0; transition: opacity 0.15s; }
  ul.loading { opacity: 0.5; }
  li { position: relative; }
  .nothing { grid-column: 1 / -1; }
  .hidden-file .look { opacity: 0.55; }
  .hidden-file .name { color: var(--muted); }
  .entry { width: 100%; }
  .look { display: grid; place-items: center; overflow: hidden; }
  .look img { width: 100%; height: 100%; object-fit: cover; }
  .pick { position: absolute; display: grid; place-items: center; width: 1.7rem; height: 1.7rem; border-radius: 50%; background: var(--raised); border: 1.5px solid var(--line); opacity: 0; }
  .pick::after { content: ""; position: absolute; inset: -0.5rem; }
  .pick :global(svg) { width: 1rem; opacity: 0; }
  li:hover .pick, .pick:focus-visible, .selected .pick { opacity: 1; }
  .selected .pick { background: var(--accent); border-color: var(--accent); color: var(--on-accent); }
  .selected .pick :global(svg) { opacity: 1; }

  .grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(9.5rem, 1fr)); gap: 0.9rem; }
  .grid .entry { display: grid; gap: 0.1rem; padding: 0.6rem 0.6rem 0.75rem; border-radius: var(--round); border: 1px solid transparent; }
  .grid .entry:hover { background: var(--surface); border-color: var(--line); }
  .grid .selected .entry { background: var(--accent-soft); border-color: var(--accent); }
  .grid .look { aspect-ratio: 4 / 3; border-radius: 12px; background: var(--scene); margin-bottom: 0.45rem; }
  .grid .look :global(span) { width: 3rem; height: 3rem; }
  .grid .name { font-weight: 540; line-height: 1.3; overflow-wrap: anywhere; display: -webkit-box; -webkit-line-clamp: 2; line-clamp: 2; -webkit-box-orient: vertical; overflow: hidden; }
  .grid .when { display: none; }
  .grid .pick { top: 1.05rem; right: 1.05rem; }

  .list { background: var(--surface); border: 1px solid var(--line); border-radius: var(--round); overflow: hidden; }
  .list li + li { border-top: 1px solid var(--line); }
  .list .entry { display: grid; grid-template-columns: 2rem 1fr 6rem 8rem; align-items: center; gap: 0.9rem; padding: 0.55rem 3.4rem 0.55rem 1rem; min-height: 3.1rem; }
  .list .entry:hover { background: var(--accent-soft); }
  .list .look { width: 2rem; height: 2rem; border-radius: 6px; }
  .list .look :global(span) { width: 1.6rem; height: 1.6rem; }
  .list .name { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .list .info, .list .when { text-align: right; font-variant-numeric: tabular-nums; }
  .list .pick { top: calc(50% - 0.85rem); right: 1rem; }

  .bar { position: fixed; z-index: 35; bottom: 1.25rem; left: 50%; translate: -50%; display: flex; align-items: center; gap: 0.2rem; padding: 0.4rem 0.7rem 0.4rem 0.4rem; border-radius: 999px; background: var(--raised); border: 1px solid var(--line); box-shadow: 0 12px 40px var(--shadow); white-space: nowrap; }
  .bar strong { margin-right: 0.6rem; font-weight: 600; }
  .bar .button { padding-inline: 0.8rem; }
  .drop { position: fixed; inset: 0.8rem; z-index: 50; display: grid; place-items: center; border-radius: 24px; border: 3px dashed var(--on-accent); background: color-mix(in srgb, var(--accent) 88%, transparent); color: var(--on-accent); font: 640 1.6rem var(--heading); pointer-events: none; }
  fieldset { border: 0; padding: 0; margin: 0; display: grid; grid-template-columns: repeat(auto-fill, minmax(9.5rem, 1fr)); gap: 0.5rem; }
  legend { font-weight: 560; margin-bottom: 0.4rem; }
  fieldset label { padding: 0.75rem 0.9rem; border-radius: var(--round-small); border: 1.5px solid var(--line); cursor: pointer; font-weight: 540; }
  fieldset label.here { border-color: var(--accent); background: var(--accent-soft); }
  fieldset label.off { opacity: 0.5; cursor: default; }
  fieldset label:focus-within { outline: 2.5px solid var(--accent); outline-offset: 2px; }
  .big { width: 100%; max-height: 62vh; object-fit: contain; border-radius: 12px; background: var(--scene); }
  audio { width: 100%; }
  pre { margin: 0; max-height: 60vh; overflow: auto; padding: 1rem; border-radius: 12px; background: var(--scene); font: 0.85rem/1.55 var(--mono); }
  .plain { display: grid; place-items: center; padding: 2rem; }
  .plain :global(span) { width: 5rem; height: 5rem; }
  @media (pointer: coarse) { .pick { opacity: 1; } }
  @media (max-width: 640px) {
    .grid { grid-template-columns: repeat(auto-fill, minmax(6.6rem, 1fr)); gap: 0.5rem; }
    .grid .entry { padding: 0.4rem 0.4rem 0.6rem; font-size: 0.9rem; }
    .grid .pick { top: 0.7rem; right: 0.7rem; }
    .list .entry { grid-template-columns: 2rem 1fr auto; }
    .list .when { display: none; }
    .bar { bottom: calc(4.9rem + env(safe-area-inset-bottom)); }
    .bar .button span { display: none; }
    .page-head .row { width: 100%; }
    .page-head .button { flex: 1; padding-inline: 0.7rem; font-size: 0.93rem; }
  }
</style>
