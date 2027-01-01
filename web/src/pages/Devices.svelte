<script lang="ts">
  import { onMount } from "svelte";
  import Clapperboard from "@lucide/svelte/icons/clapperboard";
  import Folder from "@lucide/svelte/icons/folder";
  import Monitor from "@lucide/svelte/icons/monitor";
  import Plus from "@lucide/svelte/icons/plus";
  import Search from "@lucide/svelte/icons/search";
  import Terminal from "@lucide/svelte/icons/square-terminal";
  import { api, message, type Device, type Library } from "../lib/api";
  import { systems } from "../lib/format";
  import { session, toast } from "../lib/session.svelte";
  import { dropped } from "../lib/parcels";
  import { uploadToDevice } from "../lib/transfers.svelte";
  import AddDevice from "../parts/AddDevice.svelte";
  import DeviceArt, { usual } from "../parts/DeviceArt.svelte";
  import Dialog from "../parts/Dialog.svelte";

  let devices = $state<Device[] | null>(null);
  let libraries = $state<Library[]>([]);
  let problem = $state("");
  let adding = $state(false);
  let words = $state("");
  let over = $state(0);

  async function load() {
    try {
      [devices, libraries] = await Promise.all([api<Device[]>("GET", "/devices"), api<Library[]>("GET", "/libraries")]);
      problem = "";
    } catch (error) {
      problem = message(error);
    }
  }
  onMount(() => {
    void load();
    const timer = setInterval(() => document.visibilityState === "visible" && void load(), 15_000);
    return () => clearInterval(timer);
  });

  const shown = $derived(
    (devices ?? []).filter((device) => `${device.name} ${device.group}`.toLowerCase().includes(words.toLowerCase())),
  );
  const groups = $derived([...new Set(shown.map((device) => device.group))]);
  const online = $derived((devices ?? []).filter((device) => device.online).length);
  const movies = (device: Device) => libraries.some((library) => library.device_id === device.id);
  const canSend = (device: Device) => device.online && device.access.files === "write";

  async function drop(event: DragEvent, device: Device) {
    event.preventDefault();
    over = 0;
    if (canSend(device)) {
      await dropped(event).then((parcels) => uploadToDevice(device, parcels), () => toast("That couldn't be read.", true));
    } else toast(device.online ? `You can't send files to ${device.name}.` : `${device.name} is off.`, true);
  }
</script>

<svelte:window ondragover={(event) => event.preventDefault()} ondrop={(event) => event.preventDefault()} />

<div class="page-head">
  <div>
    <h1>Devices</h1>
    {#if devices?.length}<p class="muted">{online} of {devices.length} on</p>{/if}
  </div>
  <div class="row">
    {#if (devices?.length ?? 0) > 6}
      <label class="search">
        <Search />
        <span class="sr">Find a device</span>
        <input class="input" type="search" placeholder="Find a device" bind:value={words} />
      </label>
    {/if}
    {#if session.user?.is_admin && devices?.length}
      <button class="button main" onclick={() => (adding = true)}><Plus /> Add device</button>
    {/if}
  </div>
</div>

{#if problem}<p class="problem" role="alert">{problem}</p>{/if}

{#if devices && !devices.length}
  <div class="empty">
    <div class="art"><DeviceArt shape="laptop" on={false} /></div>
    {#if session.user?.is_admin}
      <h2>No devices yet</h2>
      <p>Add a Mac, Windows or Linux computer to open its files, use its screen and terminal, and watch its movies from here.</p>
      <button class="button main" onclick={() => (adding = true)}><Plus /> Add a device</button>
    {:else}
      <h2>Nothing is shared with you yet</h2>
      <p>Ask the person who runs this Porchside to give you access to a device.</p>
    {/if}
  </div>
{/if}

{#each groups as group (group)}
  <section>
    {#if groups.length > 1 || group}<h2>{group || "Other devices"}</h2>{/if}
    <ul>
      {#each shown.filter((device) => device.group === group) as device (device.id)}
        <li
          class={{ over: over === device.id, off: !device.online }}
          ondragover={(event) => { event.preventDefault(); over = device.id; }}
          ondragleave={(event) => { if (!event.currentTarget.contains(event.relatedTarget as Node)) over = 0; }}
          ondrop={(event) => drop(event, device)}
        >
          <a class="open" href="/device/{device.id}">
            <span class="scene"><DeviceArt shape={device.icon || usual(device.os)} on={device.online} /></span>
            <strong>{device.name}</strong>
            <span class="muted small">{systems[device.os] ?? device.os}{device.online ? "" : ", off"}</span>
          </a>
          <div class="actions">
            {#if device.access.files !== "none"}<a href="/device/{device.id}/files"><Folder /> Files</a>{/if}
            {#if device.access.screen}<a href="/device/{device.id}/screen"><Monitor /> Screen</a>{/if}
            {#if device.access.terminal}<a href="/device/{device.id}/terminal"><Terminal /> Terminal</a>{/if}
            {#if movies(device)}<a href="/movies"><Clapperboard /> Movies</a>{/if}
          </div>
          {#if over === device.id}
            <div class="hint">{canSend(device) ? `Drop to send to ${device.name}` : "You can't send files here"}</div>
          {/if}
        </li>
      {/each}
    </ul>
  </section>
{/each}

{#if adding}
  <Dialog title="Add a device" onclose={() => { adding = false; void load(); }}>
    <AddDevice ondone={() => { adding = false; void load(); }} />
  </Dialog>
{/if}

<style>
  section { display: grid; gap: 0.9rem; }
  ul { list-style: none; margin: 0; padding: 0; display: grid; gap: 1.1rem; grid-template-columns: repeat(auto-fill, minmax(16.5rem, 1fr)); }
  li {
    position: relative; display: flex; flex-direction: column; background: var(--surface); border: 1px solid var(--line);
    border-radius: 22px; overflow: hidden; transition: transform 0.18s, box-shadow 0.18s, border-color 0.18s;
  }
  li:hover { transform: translateY(-3px); box-shadow: 0 14px 34px var(--shadow); }
  li.over { border-color: var(--accent); }
  .open { flex: 1; display: grid; grid-template-rows: auto auto 1fr; padding: 0 1.15rem 0.7rem; }
  .scene { overflow: hidden; margin: 0 -1.15rem 0.95rem; padding: 1.1rem 2rem 0.4rem; background: var(--scene); display: grid; place-items: center; }
  .scene :global(svg) { width: min(100%, 13rem); }
  strong { font: 620 1.16rem/1.25 var(--heading); letter-spacing: -0.015em; overflow-wrap: anywhere; }
  .off strong { color: var(--muted); }
  .actions { display: flex; border-top: 1px solid var(--line); }
  .actions a { flex: 1; display: grid; justify-items: center; align-content: center; gap: 0.3rem; padding: 0.65rem 0.2rem 0.6rem; font-size: 0.8rem; font-weight: 560; min-height: 2.9rem; }
  .actions a + a { border-left: 1px solid var(--line); }
  .actions a:hover { background: var(--accent-soft); }
  .actions :global(svg) { width: 1.2rem; height: 1.2rem; color: var(--accent); }
  .hint { position: absolute; inset: 0; display: grid; place-items: center; text-align: center; padding: 1rem; background: color-mix(in srgb, var(--accent) 92%, transparent); color: var(--on-accent); font: 620 1.15rem var(--heading); pointer-events: none; }
  .art { width: 13rem; }
  .search { position: relative; }
  .search :global(svg) { position: absolute; left: 0.8rem; inset-block: 0; margin-block: auto; width: 1.15rem; height: 1.15rem; color: var(--muted); }
  .search .input { padding-left: 2.4rem; }
  @media (max-width: 640px) {
    ul { grid-template-columns: 1fr 1fr; gap: 0.75rem; }
    .open { padding: 0 0.85rem 0.6rem; }
    .scene { margin: 0 -0.85rem 0.7rem; padding: 0.7rem 0.9rem 0.2rem; }
    strong { font-size: 1rem; }
    /* The words don't fit in two columns, so the icons stand alone. */
    .actions a { font-size: 0; gap: 0; }
    .actions :global(svg) { width: 1.3rem; height: 1.3rem; }
  }
</style>
