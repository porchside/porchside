<script lang="ts">
  import { onMount, type Snippet } from "svelte";
  import X from "@lucide/svelte/icons/x";

  let { title, onclose, children, wide = false }: { title: string; onclose: () => void; children: Snippet; wide?: boolean } =
    $props();
  let element: HTMLDialogElement;
  onMount(() => element.showModal());
</script>

<dialog bind:this={element} class={{ wide }} {onclose} aria-label={title}
  onclick={(event) => event.target === element && element.close()}>
  <div class="inside">
    <div class="head">
      <h2>{title}</h2>
      <button class="icon-button" type="button" aria-label="Close" onclick={() => element.close()}><X /></button>
    </div>
    {@render children()}
  </div>
</dialog>

<style>
  dialog {
    width: min(94vw, 30rem); max-width: none; max-height: min(90dvh, 52rem); padding: 0; border: 1px solid var(--line); border-radius: 22px;
    background: var(--surface); color: var(--ink); box-shadow: 0 24px 70px var(--shadow); overscroll-behavior: contain;
  }
  .wide { width: min(94vw, 46rem); }
  dialog::backdrop { background: rgb(8 18 14 / 0.5); }
  dialog[open] { animation: rise 0.2s ease-out; }
  @keyframes rise { from { opacity: 0; transform: translateY(14px); } }
  .inside { padding: 1.4rem 1.5rem 1.5rem; display: grid; gap: 1.2rem; }
  .head { display: flex; align-items: center; justify-content: space-between; margin-right: -0.5rem; }
  @media (max-width: 640px) {
    dialog, .wide { width: 100%; margin: auto 0 0; border-radius: 22px 22px 0 0; border-width: 1px 0 0; }
    .inside { padding: 1.2rem 1.1rem calc(1.4rem + env(safe-area-inset-bottom)); }
  }
</style>
