<script lang="ts">
  import { api, message, type User } from "../lib/api";
  import { thisBrowser } from "../lib/format";
  import { go } from "../lib/router.svelte";
  import { session } from "../lib/session.svelte";
  import AddDevice from "../parts/AddDevice.svelte";
  import DeviceArt from "../parts/DeviceArt.svelte";
  import Logo from "../parts/Logo.svelte";

  let name = $state("");
  let password = $state("");
  let code = $state("");
  let fromLink = $state(false);
  let problem = $state("");
  let busy = $state(false);
  let owner = $state<User | null>(null);
  const setup = $derived(session.setupNeeded);

  function readLink() {
    const given = new URLSearchParams(location.hash.slice(1)).get("setup");
    if (!given) return;
    code = given;
    fromLink = true;
    // Keep the code out of the address bar and the browser's history.
    history.replaceState(null, "", location.pathname);
  }
  readLink();

  async function submit(event: SubmitEvent) {
    event.preventDefault();
    busy = true;
    problem = "";
    try {
      if (setup) owner = await api<User>("POST", "/setup", { code, name, password, device: thisBrowser() });
      else session.user = await api<User>("POST", "/login", { name, password, device: thisBrowser() });
    } catch (error) {
      problem = message(error);
    }
    busy = false;
  }

  function enter() {
    session.setupNeeded = false;
    session.user = owner;
    go("/", true);
  }
</script>

<!-- Opening the link while this page is open doesn't load it again. -->
<svelte:window onhashchange={readLink} />

<main>
  <section>
    <Logo large />
    {#if owner}
      <div class="form">
        <h1>Add your first device</h1>
        <p class="muted">Any Mac, Windows or Linux computer with SSH turned on.</p>
      </div>
      <AddDevice ondone={enter} />
      <button class="button quiet" onclick={enter}>I'll do this later</button>
    {:else}
      <form class="form" onsubmit={submit}>
        <h1>{setup ? "Make this place yours" : "Welcome back"}</h1>
        {#if setup}
          <p class="muted">Create the first account. It can add devices and invite other people.</p>
          {#if !fromLink}
            <label class="field">
              <span>Setup code</span>
              <input class="input mono" bind:value={code} required autocomplete="off" spellcheck="false" />
              <small>It's at the end of the link in the server's log. Run <code>docker compose logs porchside</code> to see it.</small>
            </label>
          {/if}
        {/if}
        <label class="field">
          <span>Name</span>
          <input class="input" bind:value={name} required maxlength="40" autocomplete="username" autocapitalize="words" />
        </label>
        <label class="field">
          <span>Password</span>
          <input class="input" type="password" bind:value={password} required minlength={setup ? 10 : undefined}
            autocomplete={setup ? "new-password" : "current-password"} />
          {#if setup}<small>At least 10 characters. A few words in a row work well.</small>{/if}
        </label>
        {#if problem}<p class="problem" role="alert">{problem}</p>{/if}
        <button class="button main" disabled={busy}>{setup ? "Create account" : "Sign in"}</button>
      </form>
    {/if}
  </section>
  <aside aria-hidden="true">
    <div class="a"><DeviceArt shape="server" /></div>
    <div class="b"><DeviceArt shape="laptop" /></div>
    <div class="c"><DeviceArt shape="desktop" on={false} /></div>
    <div class="d"><DeviceArt shape="mini" /></div>
  </aside>
</main>

<style>
  main { min-height: 100dvh; display: grid; grid-template-columns: minmax(24rem, 1fr) 1.15fr; }
  section { display: grid; gap: 2rem; align-content: center; width: min(100%, 31rem); margin: 0 auto; padding: 2.5rem 1.75rem; }
  aside { background: var(--scene); display: grid; grid-template-columns: 1fr 1fr; align-content: center; gap: 2rem; padding: 3rem; overflow: hidden; }
  .b, .d { translate: 0 3.5rem; }
  @media (max-width: 860px) {
    main { grid-template-columns: 1fr; align-content: start; }
    aside { display: none; }
    section { align-content: start; padding-top: 3rem; }
  }
</style>
