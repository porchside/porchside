<script lang="ts">
  import CornerLeftUp from "@lucide/svelte/icons/corner-left-up";
  import Folder from "@lucide/svelte/icons/folder";
  import { api, message, query, type Listing } from "../lib/api";
  import { join } from "../lib/format";

  /** `path` always holds the folder that is open. */
  let { device, path = $bindable("") }: { device: number; path?: string } = $props();
  let listing = $state<Listing | null>(null);
  let problem = $state("");

  async function open(to: string) {
    problem = "";
    try {
      listing = await api<Listing>("GET", `/devices/${device}/files?${query({ path: to })}`);
      path = listing.path;
    } catch (error) {
      problem = message(error);
    }
  }
  $effect(() => {
    void device;
    listing = null;
    void open("");
  });
  const folders = $derived(listing?.entries.filter((entry) => entry.folder && !entry.name.startsWith(".")) ?? []);
</script>

<div class="picker">
  <p class="mono path">{path || "Opening…"}</p>
  {#if problem}<p class="problem" role="alert">{problem}</p>{/if}
  <div class="folders">
    {#if listing?.parent}
      <button type="button" onclick={() => open(listing!.parent!)}><CornerLeftUp /> <span>Up one folder</span></button>
    {/if}
    {#each folders as folder (folder.name)}
      <button type="button" onclick={() => open(join(path, folder.name))}><Folder /> <span>{folder.name}</span></button>
    {/each}
  </div>
  {#if listing && !folders.length}<p class="muted small">No folders in here.</p>{/if}
</div>

<style>
  .picker { display: grid; gap: 0.7rem; }
  .path { overflow-wrap: anywhere; background: var(--scene); padding: 0.55rem 0.8rem; border-radius: var(--round-small); }
  .folders { display: grid; grid-template-columns: repeat(auto-fill, minmax(9.5rem, 1fr)); gap: 0.45rem; max-height: 15rem; overflow-y: auto; }
  button { display: flex; align-items: center; gap: 0.55rem; padding: 0.6rem 0.75rem; border-radius: var(--round-small); background: var(--raised); border: 1px solid var(--line); min-width: 0; }
  button:hover { border-color: var(--accent); }
  button span { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  button :global(svg) { width: 1.15rem; flex: none; color: var(--accent); }
</style>
