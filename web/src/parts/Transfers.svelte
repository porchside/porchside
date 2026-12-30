<script lang="ts">
  import { onMount } from "svelte";
  import { fly } from "svelte/transition";
  import ArrowRight from "@lucide/svelte/icons/arrow-right";
  import ChevronDown from "@lucide/svelte/icons/chevron-down";
  import X from "@lucide/svelte/icons/x";
  import { api } from "../lib/api";
  import { size } from "../lib/format";
  import { transfers, watchCopies } from "../lib/transfers.svelte";

  onMount(() => void watchCopies());

  const all = $derived([
    ...transfers.uploads.map((item) => ({ ...item, key: `u${item.id}`, from: "this browser", cancel: item.cancel })),
    ...transfers.copies.map((item) => ({ ...item, key: `c${item.id}`, note: "", cancel: () => void api("DELETE", `/copies/${item.id}`) })),
  ]);
  const active = $derived(all.filter((item) => item.stage === "running" || item.stage === "waiting"));
  const total = $derived(active.reduce((sum, item) => sum + item.total, 0));
  const copied = $derived(active.reduce((sum, item) => sum + item.copied, 0));
  const words = { waiting: "Waiting", running: "", done: "Done", failed: "Failed", cancelled: "Cancelled" };

  // Leaving the page would stop uploads, so let the browser ask first.
  function leaving(event: BeforeUnloadEvent) {
    if (transfers.uploads.some((item) => item.stage === "running" || item.stage === "waiting")) event.preventDefault();
  }
</script>

<svelte:window onbeforeunload={leaving} />

{#if transfers.open}
  <section aria-label="Transfers" transition:fly={{ y: 24, duration: 200 }}>
    <div class="row spread">
      <h2 class="small-head">{active.length ? `Sending ${active.length} ${active.length === 1 ? "item" : "items"}` : "Transfers"}</h2>
      <button class="icon-button" aria-label="Hide transfers" onclick={() => (transfers.open = false)}><ChevronDown /></button>
    </div>
    <ul>
      {#each all as item (item.key)}
        <li>
          <div class="text">
            <strong>{item.name}</strong>
            <span class="muted small way">{item.from} <ArrowRight /> {item.to}</span>
            {#if item.stage === "running"}
              <progress max={item.total || 1} value={item.copied}></progress>
              <span class="muted small">{size(item.copied)} of {size(item.total)}</span>
            {:else}
              <span class={["small", { bad: item.stage === "failed" }]}>{item.error ?? ((item.stage === "done" && item.note) || words[item.stage])}</span>
            {/if}
          </div>
          {#if item.stage === "running" || item.stage === "waiting"}
            <button class="icon-button" aria-label="Cancel {item.name}" onclick={item.cancel}><X /></button>
          {/if}
        </li>
      {:else}
        <li class="muted">Nothing has been sent yet.</li>
      {/each}
    </ul>
  </section>
{:else if active.length}
  <button class="pill" onclick={() => (transfers.open = true)} transition:fly={{ y: 24, duration: 200 }}>
    Sending {active.length}
    <progress max={total || 1} value={copied}></progress>
  </button>
{/if}

<style>
  section, .pill { position: fixed; right: 1.25rem; bottom: 1.25rem; z-index: 40; background: var(--raised); border: 1px solid var(--line); box-shadow: 0 12px 40px var(--shadow); }
  section { width: min(24rem, calc(100vw - 2rem)); border-radius: var(--round); padding: 0.9rem 0.6rem 0.6rem 1.1rem; }
  ul { list-style: none; margin: 0.3rem 0 0; padding: 0 0.5rem 0 0; max-height: 18rem; overflow-y: auto; }
  li { display: flex; align-items: center; gap: 0.5rem; padding: 0.6rem 0; border-top: 1px solid var(--line); }
  .text { flex: 1; min-width: 0; display: grid; gap: 0.15rem; }
  strong { font-weight: 560; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .way { display: flex; align-items: center; gap: 0.3rem; }
  .way :global(svg) { width: 0.85rem; height: 0.85rem; }
  .bad { color: var(--danger); }
  .pill { display: flex; align-items: center; gap: 0.7rem; border-radius: 999px; padding: 0.65rem 1.1rem; font-weight: 560; }
  progress { appearance: none; width: 100%; height: 6px; border: 0; border-radius: 3px; overflow: hidden; background: var(--line); }
  .pill progress { width: 5rem; }
  progress::-webkit-progress-bar { background: var(--line); }
  progress::-webkit-progress-value { background: var(--accent); }
  progress::-moz-progress-bar { background: var(--accent); }
  @media (max-width: 640px) { section, .pill { right: 1rem; bottom: calc(5rem + env(safe-area-inset-bottom)); } }
</style>
