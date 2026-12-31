<script lang="ts">
  import { api, message, type User } from "../lib/api";
  import { thisBrowser } from "../lib/format";
  import { go } from "../lib/router.svelte";
  import { session } from "../lib/session.svelte";
  import LinkTv from "../parts/LinkTv.svelte";
  import Logo from "../parts/Logo.svelte";

  /** Where the pictures lead that phones read: from a TV, or from the settings. */
  let { tv }: { tv: boolean } = $props();
  const given = location.hash.slice(1);
  let problem = $state("");
  let busy = $state(false);
  const app = `porchside://pair?${new URLSearchParams({ server: location.origin, secret: given })}`;
  // It is as good as a password, so it doesn't stay in the browser's history.
  history.replaceState(null, "", location.pathname);

  async function here() {
    busy = true;
    try {
      session.user = await api<User>("POST", "/pair/accept", { secret: given, name: thisBrowser() });
      go("/", true);
    } catch (error) {
      problem = message(error);
    }
    busy = false;
  }
</script>

<main>
  <Logo large />
  {#if tv}
    <h1>Sign in a TV</h1>
    <LinkTv code={given} ondone={() => go("/", true)} />
  {:else if given}
    <div class="form">
      <h1>Porchside on this device</h1>
      <a class="button main" href={app}>Open the Porchside app</a>
      <button class="button" disabled={busy} onclick={here}>Use this browser instead</button>
      {#if problem}<p class="problem" role="alert">{problem}</p>{/if}
      <p class="small muted">You're signed in either way, without a password.</p>
    </div>
  {:else}
    <p>Open Settings on a computer where you're signed in, and choose Add a phone.</p>
    <a class="button main" href="/">Open Porchside</a>
  {/if}
</main>

<style>
  main { min-height: 100dvh; width: min(100%, 27rem); margin: 0 auto; padding: 2.5rem 1.5rem; display: grid; gap: 1.6rem; align-content: center; }
  .button { justify-content: center; }
  @media (max-width: 860px) { main { align-content: start; padding-top: 3rem; } }
</style>
