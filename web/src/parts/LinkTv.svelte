<script lang="ts">
  import { api, message } from "../lib/api";

  let { code = "", ondone }: { code?: string; ondone: () => void } = $props();
  // svelte-ignore state_referenced_locally
  let typed = $state(code);
  type Asking = { name: string; address: string; near: boolean };
  let found = $state<Asking>();
  let problem = $state("");
  let busy = $state(false);
  let done = $state("");

  async function attempt(work: () => Promise<void>) {
    busy = true;
    problem = "";
    try {
      await work();
    } catch (error) {
      problem = message(error);
    }
    busy = false;
  }
  const address = () => `/pair/code/${encodeURIComponent(typed.trim())}`;
  const look = () => attempt(async () => {
    found = await api<Asking>("GET", address());
  });
  const answer = (allow: boolean) => attempt(async () => {
    await api("POST", address(), { allow });
    done = allow ? `${found!.name} is signed in now.` : "It stays signed out.";
  });
  // svelte-ignore state_referenced_locally
  if (code) void look();
</script>

{#if done}
  <div class="form">
    <p role="status">{done}</p>
    <button class="button main" onclick={ondone}>Done</button>
  </div>
{:else if found}
  <div class="form">
    <p>Sign in <strong>{found.name}</strong> as you? It can then use everything that you can use here.</p>
    <p class="note small">Only say yes if you see <strong class="mono">{typed.toUpperCase()}</strong> on your own screen right now. If someone sent you this code, say no.</p>
    {#if !found.near}
      <p class="note small">It isn't in the same network as you. It asks from <strong class="mono">{found.address}</strong>.</p>
    {/if}
    {#if problem}<p class="problem" role="alert">{problem}</p>{/if}
    <div class="row">
      <button class="button main" disabled={busy} onclick={() => answer(true)}>Yes, sign it in</button>
      <button class="button" disabled={busy} onclick={() => answer(false)}>No</button>
    </div>
  </div>
{:else}
  <form class="form" onsubmit={(event) => { event.preventDefault(); void look(); }}>
    <p class="muted">Open Porchside on the TV. It shows a code with six letters and numbers.</p>
    <label class="field">
      <span>Code</span>
      <input class="input mono code" bind:value={typed} required maxlength="12" placeholder="ABC-123" autocomplete="off" autocapitalize="characters" spellcheck="false" />
    </label>
    {#if problem}<p class="problem" role="alert">{problem}</p>{/if}
    <button class="button main" disabled={busy}>Next</button>
  </form>
{/if}

<style>
  .code { font-size: 1.5rem; letter-spacing: 0.12em; text-transform: uppercase; }
</style>
