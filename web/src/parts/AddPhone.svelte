<script lang="ts">
  import { onMount } from "svelte";
  import { api, message } from "../lib/api";
  import Squares from "./Squares.svelte";

  let { ondone }: { ondone: () => void } = $props();
  let rows = $state<string[]>([]);
  let problem = $state("");
  const here = ["localhost", "127.0.0.1", "[::1]"].includes(location.hostname);

  onMount(() => {
    let timer: ReturnType<typeof setTimeout>;
    async function renew() {
      try {
        const offer = await api<{ seconds: number; squares: string[] }>("POST", "/pair/offer", { address: location.origin });
        [rows, problem] = [offer.squares, ""];
        timer = setTimeout(renew, (offer.seconds - 20) * 1000);
      } catch (error) {
        [rows, problem] = [[], message(error)];
      }
    }
    void renew();
    return () => clearTimeout(timer);
  });
</script>

<div class="form">
  <p class="muted">Open the camera on the phone or tablet, and point it at this picture. It is signed in as you then.</p>
  {#if here}
    <p class="note small">Open Porchside here with the address that the phone would use first. The one in your address bar only works on this computer.</p>
  {:else if rows.length}
    <Squares {rows} label="A picture for the camera of a phone" />
    <p class="small muted">Don't show this to anyone else. It works once, and for five minutes.</p>
  {/if}
  {#if problem}<p class="problem" role="alert">{problem}</p>{/if}
  <button class="button main" onclick={ondone}>Done</button>
</div>
