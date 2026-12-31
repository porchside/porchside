<script lang="ts">
  import { onMount } from "svelte";
  import { fly } from "svelte/transition";
  import LayoutGrid from "@lucide/svelte/icons/layout-grid";
  import Clapperboard from "@lucide/svelte/icons/clapperboard";
  import Settings from "@lucide/svelte/icons/settings";
  import { api, message, type User } from "./lib/api";
  import { go, route } from "./lib/router.svelte";
  import { session, toasts } from "./lib/session.svelte";
  import Logo from "./parts/Logo.svelte";
  import Transfers from "./parts/Transfers.svelte";
  import JoinPage from "./pages/Join.svelte";
  import DevicesPage from "./pages/Devices.svelte";
  import DevicePage from "./pages/Device.svelte";
  import FilesPage from "./pages/Files.svelte";
  import MoviesPage from "./pages/Movies.svelte";
  import PlayerPage from "./pages/Player.svelte";
  import SettingsPage from "./pages/Settings.svelte";
  import ScreenPage from "./pages/Screen.svelte";
  import TerminalPage from "./pages/Terminal.svelte";
  import Welcome from "./pages/Welcome.svelte";

  let problem = $state("");

  async function load() {
    problem = "";
    try {
      const status = await api<{ user: User | null; setup_needed: boolean; version: string }>("GET", "/status");
      session.user = status.user;
      session.setupNeeded = status.setup_needed;
      session.version = status.version;
      session.ready = true;
    } catch (error) {
      problem = message(error);
    }
  }
  onMount(load);

  const parts = $derived(route.path.split("/").filter(Boolean));
  const area = $derived(parts[0] === "device" ? "" : (parts[0] ?? ""));
  const id = $derived(Number(parts[1]));
  const tabs = [
    { path: "/", area: "", name: "Devices", icon: LayoutGrid },
    { path: "/movies", area: "movies", name: "Movies", icon: Clapperboard },
    { path: "/settings", area: "settings", name: "Settings", icon: Settings },
  ];
  // Films, terminals and the screens of devices use all of the window.
  const full = $derived(parts[0] === "watch" || parts[2] === "terminal" || parts[2] === "screen");

  $effect(() => {
    const known = ["", "app", "link", "device", "movies", "watch", "settings"];
    if (session.user && !known.includes(parts[0] ?? "")) go("/", true);
  });
</script>

{#if problem}
  <main class="page">
    <div class="empty">
      <Logo />
      <p>{problem}</p>
      <button class="button main" onclick={load}>Try again</button>
    </div>
  </main>
{:else if !session.ready}
  <main class="page" aria-busy="true"></main>
{:else if parts[0] === "app" && !session.setupNeeded}
  <JoinPage tv={false} />
{:else if !session.user}
  <Welcome />
{:else if parts[0] === "link"}
  <JoinPage tv />
{:else}
  {#if !full}
    <header>
      <a class="brand" href="/" aria-label="Porchside, all devices"><Logo /></a>
      <nav aria-label="Main">
        {#each tabs as tab (tab.path)}
          <a href={tab.path} class={{ here: area === tab.area }} aria-current={area === tab.area ? "page" : undefined}>
            <tab.icon />
            <span>{tab.name}</span>
          </a>
        {/each}
      </nav>
      <span class="who muted small">{session.user.name}</span>
    </header>
  {/if}
  <main class={{ page: !full }}>
    {#if parts[0] === "device"}
      {#key id}
        {#if parts[2] === "files"}
          <FilesPage {id} />
        {:else if parts[2] === "screen"}
          <ScreenPage {id} />
        {:else if parts[2] === "terminal"}
          <TerminalPage {id} />
        {:else}
          <DevicePage {id} />
        {/if}
      {/key}
    {:else if parts[0] === "movies"}
      <MoviesPage show={parts[1] ? decodeURIComponent(parts[1]) : ""} />
    {:else if parts[0] === "watch"}
      {#key id}<PlayerPage {id} />{/key}
    {:else if parts[0] === "settings"}
      <SettingsPage section={parts[1] ?? ""} />
    {:else}
      <DevicesPage />
    {/if}
  </main>
  {#if parts[0] !== "watch"}<Transfers />{/if}
{/if}

<div class="toasts" aria-live="polite">
  {#each toasts as item (item.id)}
    <p class={{ bad: item.bad }} transition:fly={{ y: 16, duration: 180 }}>{item.text}</p>
  {/each}
</div>

<style>
  header {
    position: sticky; top: 0; z-index: 20; display: grid; grid-template-columns: 1fr auto 1fr; align-items: center;
    padding: 0.7rem max(1.25rem, calc((100% - 80rem) / 2)); background: color-mix(in srgb, var(--bg) 86%, transparent);
    backdrop-filter: blur(14px);
  }
  .brand { justify-self: start; }
  .who { justify-self: end; }
  nav { display: flex; gap: 0.25rem; padding: 0.25rem; border-radius: 999px; background: var(--surface); border: 1px solid var(--line); }
  nav a { display: flex; align-items: center; gap: 0.5rem; padding: 0.42rem 1rem; border-radius: 999px; font-weight: 560; color: var(--muted); }
  nav a:hover { color: var(--ink); }
  nav a.here { background: var(--accent); color: var(--on-accent); }
  nav :global(svg) { width: 1.1rem; height: 1.1rem; }
  .toasts { position: fixed; inset: auto 0 1.5rem; z-index: 60; display: grid; justify-items: center; gap: 0.5rem; pointer-events: none; }
  .toasts p { background: var(--ink); color: var(--bg); padding: 0.65rem 1.1rem; border-radius: 1.2rem; box-shadow: 0 8px 24px var(--shadow); max-width: min(92vw, 34rem); }
  .toasts p.bad { background: var(--danger); color: light-dark(#fff, #2b0b06); }
  @media (max-width: 640px) {
    /* A blurred header would hold the bottom tabs inside itself. */
    header { grid-template-columns: 1fr auto; padding: 0.7rem 1rem; backdrop-filter: none; background: var(--bg); }
    nav {
      position: fixed; inset: auto 0 0; z-index: 30; border-radius: 0; border-width: 1px 0 0; justify-content: space-around;
      padding: 0.4rem 0.5rem calc(0.4rem + env(safe-area-inset-bottom));
    }
    nav a { flex-direction: column; gap: 0.15rem; font-size: 0.78rem; padding: 0.35rem 1.3rem; }
    nav a.here { background: none; color: var(--accent); }
    nav :global(svg) { width: 1.4rem; height: 1.4rem; }
    .toasts { bottom: 5.5rem; }
  }
</style>
