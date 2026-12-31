<script lang="ts">
  import ArrowLeft from "@lucide/svelte/icons/arrow-left";
  import Clapperboard from "@lucide/svelte/icons/clapperboard";
  import Folder from "@lucide/svelte/icons/folder";
  import Monitor from "@lucide/svelte/icons/monitor";
  import Pencil from "@lucide/svelte/icons/pencil";
  import Terminal from "@lucide/svelte/icons/square-terminal";
  import Trash from "@lucide/svelte/icons/trash-2";
  import Users from "@lucide/svelte/icons/users";
  import { api, message, type Access, type Device, type Library, type User } from "../lib/api";
  import { systems } from "../lib/format";
  import { go } from "../lib/router.svelte";
  import { session, toast } from "../lib/session.svelte";
  import Confirm from "../parts/Confirm.svelte";
  import DeviceArt, { shapes, usual } from "../parts/DeviceArt.svelte";
  import Dialog from "../parts/Dialog.svelte";

  let { id }: { id: number } = $props();
  let device = $state<Device | null>(null);
  let films = $state(0);
  let problem = $state("");
  let dialog = $state<"" | "edit" | "people" | "remove">("");
  let form = $state({ name: "", icon: "", group: "" });
  let people = $state<(User & { access: Access })[]>([]);

  async function load() {
    try {
      const [devices, libraries] = await Promise.all([api<Device[]>("GET", "/devices"), api<Library[]>("GET", "/libraries")]);
      device = devices.find((item) => item.id === id) ?? null;
      if (!device) problem = "This device doesn't exist, or isn't shared with you.";
      films = libraries.filter((library) => library.device_id === id).reduce((sum, library) => sum + library.items, 0);
    } catch (error) {
      problem = message(error);
    }
  }
  void load();

  function edit() {
    form = { name: device!.name, icon: device!.icon || usual(device!.os), group: device!.group };
    dialog = "edit";
  }

  async function save(event: SubmitEvent) {
    event.preventDefault();
    try {
      await api("PATCH", `/devices/${id}`, form);
      dialog = "";
      await load();
    } catch (error) {
      toast(message(error), true);
    }
  }

  async function remove() {
    const { key_removed } = await api<{ key_removed: boolean }>("DELETE", `/devices/${id}`);
    go("/");
    if (key_removed) return;
    toast(`${device!.name} couldn't be reached, so it still accepts Porchside's key. To change that, delete the line that ends in "porchside" from .ssh/authorized_keys on it.`, true);
  }

  async function openPeople() {
    try {
      const [users, access] = await Promise.all([
        api<User[]>("GET", "/users"),
        api<{ user_id: number; access: Access }[]>("GET", `/devices/${id}/access`),
      ]);
      people = users
        .filter((user) => !user.is_admin)
        .map((user) => ({
          ...user,
          access: access.find((item) => item.user_id === user.id)?.access ?? { files: "none", terminal: false, screen: false, folder: "" },
        }));
      dialog = "people";
    } catch (error) {
      toast(message(error), true);
    }
  }

  async function setAccess(person: User & { access: Access }) {
    try {
      await api("PUT", `/devices/${id}/access/${person.id}`, person.access);
      toast(`Saved for ${person.name}`);
    } catch (error) {
      toast(message(error), true);
    }
  }
</script>

<a class="back muted" href="/"><ArrowLeft /> Devices</a>
{#if problem}<p class="problem" role="alert">{problem}</p>{/if}
{#if device}
  <div class="hero">
    <div class="scene"><DeviceArt shape={device.icon || usual(device.os)} on={device.online} /></div>
    <div class="about">
      <h1>{device.name}</h1>
      <p class="muted">{systems[device.os] ?? device.os}, {device.online ? "on" : "off or not reachable"}</p>
      <p class="muted small mono">{device.username}@{device.host}{device.port === 22 ? "" : `:${device.port}`}</p>
      {#if session.user?.is_admin}
        <div class="row">
          <button class="button" onclick={edit}><Pencil /> Edit</button>
          <button class="button" onclick={openPeople}><Users /> Who can use it</button>
          <button class="button danger" onclick={() => (dialog = "remove")}><Trash /> Remove</button>
        </div>
      {/if}
    </div>
  </div>
  <div class="tiles">
    {#if device.access.files !== "none"}
      <a href="/device/{id}/files"><Folder /><strong>Files</strong><span class="muted small">{device.access.files === "write" ? "Open, send and change files" : "Open and download files"}</span></a>
    {/if}
    {#if device.access.screen}
      <a href="/device/{id}/screen"><Monitor /><strong>Screen</strong><span class="muted small">Use {device.name} as if you sat in front of it</span></a>
    {/if}
    {#if device.access.terminal}
      <a href="/device/{id}/terminal"><Terminal /><strong>Terminal</strong><span class="muted small">Run commands on {device.name}</span></a>
    {/if}
    {#if films}
      <a href="/movies"><Clapperboard /><strong>Movies</strong><span class="muted small">{films} on this device</span></a>
    {:else if session.user?.is_admin}
      <a class="suggest" href="/settings/libraries"><Clapperboard /><strong>Add movies</strong><span class="muted small">Choose a folder with movies or shows</span></a>
    {/if}
  </div>
{/if}

{#if dialog === "edit"}
  <Dialog title="Edit {device!.name}" onclose={() => (dialog = "")}>
    <form class="form" onsubmit={save}>
      <label class="field"><span>Name</span><input class="input" bind:value={form.name} required maxlength="40" /></label>
      <label class="field">
        <span>Looks like</span>
        <select class="input" bind:value={form.icon}>
          {#each shapes as shape (shape)}<option value={shape}>{shape === "mini" ? "Small box" : shape[0].toUpperCase() + shape.slice(1)}</option>{/each}
        </select>
      </label>
      <label class="field"><span>Group</span><input class="input" bind:value={form.group} placeholder="Such as Home or Work" maxlength="40" /></label>
      <button class="button main">Save</button>
    </form>
  </Dialog>
{:else if dialog === "people"}
  <Dialog title="Who can use {device!.name}" wide onclose={() => (dialog = "")}>
    <p class="muted">Admins can always use every device.</p>
    {#each people as person (person.id)}
      <div class="person">
        <h3>{person.name}</h3>
        <label class="field">
          <span>Files</span>
          <select class="input" bind:value={person.access.files} onchange={() => setAccess(person)}>
            <option value="none">No access</option>
            <option value="read">Can open and download</option>
            <option value="write">Can also send, change and delete</option>
          </select>
        </label>
        {#if person.access.files !== "none"}
          <label class="field">
            <span>Only inside this folder</span>
            <input class="input mono" bind:value={person.access.folder} onchange={() => setAccess(person)} placeholder="Every folder" spellcheck="false" />
          </label>
        {/if}
        <label class="check">
          <input type="checkbox" bind:checked={person.access.terminal} onchange={() => setAccess(person)} /> Can use the terminal
        </label>
        <label class="check">
          <input type="checkbox" bind:checked={person.access.screen} onchange={() => setAccess(person)} /> Can use the screen
        </label>
        {#if person.access.terminal}
          <p class="small note">With the terminal, {person.name} can reach everything {device!.username} can on this device, including files outside the folder above.</p>
        {:else if person.access.screen}
          <p class="small note">With the screen, {person.name} can do everything that the account they sign in with can, including with files outside the folder above.</p>
        {:else if person.access.files === "write"}
          <p class="small note">
            {person.access.folder ? "" : "Someone who can change every file can also change how the device works. "}Choose a folder that only has
            what you share. A home folder has hidden files that decide who can sign in to the device.
          </p>
        {/if}
      </div>
    {:else}
      <p>There's nobody else yet. Add people in <a class="link" href="/settings/people">Settings</a>.</p>
    {/each}
  </Dialog>
{:else if dialog === "remove"}
  <Confirm title="Remove {device!.name}?" action="Remove" onclose={() => (dialog = "")}
    text="Its movies and everyone's access disappear from Porchside, and Porchside can't sign in to it any more. Your files on it stay."
    run={remove} />
{/if}

<style>
  .back { display: inline-flex; align-items: center; gap: 0.4rem; justify-self: start; font-weight: 560; }
  .back :global(svg) { width: 1.1rem; }
  .hero { display: grid; grid-template-columns: minmax(14rem, 22rem) 1fr; background: var(--surface); border: 1px solid var(--line); border-radius: 24px; overflow: hidden; }
  .scene { overflow: hidden; background: var(--scene); padding: 1.75rem 2rem 1rem; }
  .about { padding: 1.75rem 2rem; display: grid; gap: 0.35rem; align-content: center; }
  .about .row { margin-top: 1rem; }
  .tiles { display: grid; grid-template-columns: repeat(auto-fill, minmax(15rem, 1fr)); gap: 1.1rem; }
  .tiles a { display: grid; gap: 0.15rem; padding: 1.4rem; border-radius: 20px; background: var(--surface); border: 1px solid var(--line); transition: transform 0.18s, border-color 0.18s; }
  .tiles a:hover { transform: translateY(-2px); border-color: var(--accent); }
  .tiles :global(svg) { width: 2rem; height: 2rem; color: var(--accent); stroke-width: 1.6; margin-bottom: 0.9rem; }
  .tiles strong { font: 620 1.2rem var(--heading); }
  .tiles .suggest { border-style: dashed; background: none; }
  .person { display: grid; gap: 0.8rem; padding: 1.1rem; border-radius: var(--round); background: var(--raised); border: 1px solid var(--line); }
  .link { color: var(--accent); font-weight: 560; text-decoration: underline; }
  @media (max-width: 640px) {
    .hero { grid-template-columns: 1fr; }
    .scene { display: grid; justify-items: center; padding: 1rem 1rem 0.4rem; }
    .scene :global(svg) { width: 12rem; }
    .about { padding: 1.2rem; }
    .tiles { grid-template-columns: 1fr 1fr; gap: 0.75rem; }
    .tiles a { padding: 1rem; }
  }
</style>
