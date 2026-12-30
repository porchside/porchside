<script lang="ts">
  import Check from "@lucide/svelte/icons/check";
  import Copy from "@lucide/svelte/icons/copy";
  import { toast } from "../lib/session.svelte";

  let { text }: { text: string } = $props();
  let copied = $state(false);

  async function copy() {
    try {
      await navigator.clipboard.writeText(text);
      copied = true;
      setTimeout(() => (copied = false), 1600);
    } catch {
      // Browsers only allow this on https and localhost.
      toast("Your browser doesn't allow copying here. Select the text instead.", true);
    }
  }
</script>

<div>
  <!-- svelte-ignore a11y_no_noninteractive_tabindex (so that a keyboard can scroll it) -->
  <code class="command" tabindex="0">{text}</code>
  <button class="icon-button" type="button" aria-label="Copy" onclick={copy}>
    {#if copied}<Check />{:else}<Copy />{/if}
  </button>
</div>

<style>
  div { display: grid; grid-template-columns: minmax(0, 1fr) auto; gap: 0.35rem; align-items: center; }
</style>
