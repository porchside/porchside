<script lang="ts">
  import { message } from "../lib/api";
  import Dialog from "./Dialog.svelte";

  let { title, text, action, run, onclose }: { title: string; text: string; action: string; run: () => Promise<unknown>; onclose: () => void } =
    $props();
  let busy = $state(false);
  let problem = $state("");

  async function confirm() {
    busy = true;
    problem = "";
    try {
      await run();
      onclose();
    } catch (error) {
      problem = message(error);
      busy = false;
    }
  }
</script>

<Dialog {title} {onclose}>
  <p>{text}</p>
  {#if problem}<p class="problem" role="alert">{problem}</p>{/if}
  <div class="row">
    <button class="button danger" disabled={busy} onclick={confirm}>{action}</button>
    <button class="button quiet" onclick={onclose}>Keep it</button>
  </div>
</Dialog>
