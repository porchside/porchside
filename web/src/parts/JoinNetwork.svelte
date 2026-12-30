<script lang="ts">
  import { api, message } from "../lib/api";
  import Command from "./Command.svelte";

  let { onjoined }: { onjoined: () => void } = $props();
  let system = $state<"mac" | "windows" | "linux">("linux");
  let join = $state<{ address: string; key: string } | null>(null);
  let problem = $state("");

  api<{ address: string; key: string }>("POST", "/network/keys")
    .then((made) => (join = made))
    .catch((error) => (problem = message(error)));

  const up = $derived(join ? `tailscale up --login-server ${join.address} --auth-key ${join.key}` : "");
  const names = { linux: "Linux", mac: "Mac", windows: "Windows" };
</script>

<div class="form">
  <p>On the computer you want to add, do these two steps. It then appears here.</p>
  <div class="tabs" role="tablist" aria-label="Its system">
    {#each Object.entries(names) as [key, label] (key)}
      <button type="button" role="tab" aria-selected={system === key} class={{ here: system === key }} onclick={() => (system = key as typeof system)}>{label}</button>
    {/each}
  </div>
  <div class="field">
    <span>1. Install the Tailscale app</span>
    {#if system === "linux"}
      <Command text="curl -fsSL https://tailscale.com/install.sh | sh" />
    {:else if system === "mac"}
      <Command text="brew install --cask tailscale-app" />
      <small>Or download it from tailscale.com/download. You don't need a Tailscale account.</small>
    {:else}
      <Command text="winget install Tailscale.Tailscale" />
      <small>Or download it from tailscale.com/download. You don't need a Tailscale account.</small>
    {/if}
  </div>
  <div class="field">
    <span>2. Connect it to your network{system === "windows" ? ", in PowerShell as an administrator" : ""}</span>
    {#if problem}
      <p class="problem" role="alert">{problem}</p>
    {:else}
      <Command text={join ? (system === "linux" ? `sudo ${up}` : up) : "Making a key…"} />
      <small>This works for one computer, within the next hour. Don't share it. Porchside can reach the computers you add, but they can't reach each other.</small>
    {/if}
  </div>
  <button class="button main" type="button" onclick={onjoined}>I've done this</button>
</div>

<style>
  .tabs { display: flex; gap: 0.3rem; padding: 0.25rem; background: var(--scene); border-radius: 999px; }
  .tabs button { flex: 1; text-align: center; padding: 0.4rem; border-radius: 999px; font-weight: 560; color: var(--muted); }
  .tabs .here { background: var(--raised); color: var(--ink); }
</style>
