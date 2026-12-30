<script lang="ts">
  import { api, message, type Device, type Network } from "../lib/api";
  import { systems } from "../lib/format";
  import Command from "./Command.svelte";
  import DeviceArt, { shapes, usual } from "./DeviceArt.svelte";
  import JoinNetwork from "./JoinNetwork.svelte";

  let { ondone }: { ondone: (device: Device) => void } = $props();

  let step = $state<"find" | "sign-in" | "name">("find");
  let busy = $state(false);
  let problem = $state("");
  let host = $state("");
  let port = $state(22);
  let fingerprint = $state("");
  let username = $state("");
  let password = $state("");
  let hasKey = $state(false);
  let publicKey = $state("");
  let name = $state("");
  let icon = $state("");
  let group = $state("");
  let device = $state<Device | null>(null);
  let network = $state<Network | null>(null);
  let joining = $state(false);

  const loadNetwork = async () => (network = await api<Network>("GET", "/network").catch(() => null));
  void loadNetwork();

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

  const find = () =>
    attempt(async () => {
      const found = await api<{ fingerprint: string; public_key: string }>("POST", "/devices/probe", { host, port });
      fingerprint = found.fingerprint;
      publicKey = found.public_key;
      step = "sign-in";
    });

  const signIn = () =>
    attempt(async () => {
      const added = await api<Device>("POST", "/devices", {
        name: name || host, host, port, username, fingerprint, password: hasKey ? "" : password,
      });
      password = "";
      device = added;
      icon = usual(added.os);
      if (!name) name = `${username}'s ${systems[added.os] ?? "device"}`;
      step = "name";
    });

  const finish = () =>
    attempt(async () => {
      ondone(await api<Device>("PATCH", `/devices/${device!.id}`, { name, icon, group }));
    });

  function choose(node: { name: string; address: string }) {
    host = node.address;
    name = node.name;
    void find();
  }
</script>

{#if step === "find"}
  {#if joining}
    <JoinNetwork onjoined={() => { joining = false; void loadNetwork(); }} />
  {:else}
    {#if network?.enabled}
      <div class="form">
        <h2 class="small-head">On your network</h2>
        <div class="nodes">
          {#each network.nodes as node (node.address)}
            <button type="button" class="node" disabled={!node.online || busy} onclick={() => choose(node)}>
              <span class={["dot", { on: node.online }]}></span>
              <strong>{node.name}</strong>
              <span class="muted small mono">{node.address}</span>
            </button>
          {/each}
          <button type="button" class="node join" onclick={() => (joining = true)}>
            <strong>Connect another</strong>
            <span class="muted small">Add a computer to your network first</span>
          </button>
        </div>
      </div>
    {/if}
    <form class="form" onsubmit={(event) => { event.preventDefault(); void find(); }}>
      <div class="address">
        <label class="field">
          <span>{network?.enabled ? "Or type its address" : "Address of the device"}</span>
          <input class="input" bind:value={host} required placeholder="100.64.0.5 or studio.local" autocapitalize="off" autocomplete="off" spellcheck="false" />
        </label>
        <label class="field">
          <span>Port</span>
          <input class="input" type="number" min="1" max="65535" bind:value={port} required />
        </label>
      </div>
      {#if problem}<p class="problem" role="alert">{problem}</p>{/if}
      <button class="button main" disabled={busy}>{busy ? "Looking for it…" : "Find it"}</button>
      <details>
        <summary>How do I turn on SSH on that device?</summary>
        <div class="form help">
          <p><strong>Mac.</strong> Open System Settings, General, Sharing, and turn on Remote Login.</p>
          <p><strong>Windows.</strong> Open PowerShell as an administrator and run:</p>
          <Command text="Add-WindowsCapability -Online -Name OpenSSH.Server~~~~0.0.1.0; Set-Service sshd -StartupType Automatic; Start-Service sshd" />
          <p>Some versions only let administrators in. To allow another account, also run:</p>
          <Command text='Add-LocalGroupMember -Group "OpenSSH Users" -Member "the account name"' />
          <p><strong>Ubuntu, Debian and Raspberry Pi.</strong> Run:</p>
          <Command text="sudo apt install openssh-server" />
          <p><strong>Fedora and similar.</strong> Run:</p>
          <Command text="sudo systemctl enable --now sshd" />
        </div>
      </details>
    </form>
  {/if}
{:else if step === "sign-in"}
  <form class="form" onsubmit={(event) => { event.preventDefault(); void signIn(); }}>
    <p>Found it. Sign in with the name and password you use on that device.</p>
    <label class="field">
      <span>User name on the device</span>
      <input class="input" bind:value={username} required autocapitalize="off" autocomplete="off" spellcheck="false" />
    </label>
    {#if hasKey}
      <div class="field">
        <span>Add this line to <code>~/.ssh/authorized_keys</code> on the device</span>
        <Command text={publicKey} />
      </div>
    {:else}
      <label class="field">
        <span>Password on the device</span>
        <input class="input" type="password" bind:value={password} required autocomplete="off" />
        <small>Used once to let Porchside in with its own key. It isn't saved.</small>
      </label>
    {/if}
    <label class="check"><input type="checkbox" bind:checked={hasKey} /> I'd rather add Porchside's key myself</label>
    <details>
      <summary>Check that it's the right device</summary>
      <p class="small help">
        Its identity is <code class="finger">{fingerprint}</code>. Porchside will refuse to connect if this ever changes. To compare,
        run <code>ssh-keyscan localhost | ssh-keygen -lf -</code> on the device.
      </p>
    </details>
    {#if problem}<p class="problem" role="alert">{problem}</p>{/if}
    <div class="row">
      <button class="button main" disabled={busy}>{busy ? "Signing in…" : "Sign in"}</button>
      <button class="button quiet" type="button" onclick={() => { step = "find"; problem = ""; }}>Back</button>
    </div>
  </form>
{:else}
  <form class="form" onsubmit={(event) => { event.preventDefault(); void finish(); }}>
    <p>It's connected. What should it be called?</p>
    <label class="field">
      <span>Name</span>
      <input class="input" bind:value={name} required maxlength="40" />
    </label>
    <fieldset>
      <legend>Looks like</legend>
      {#each shapes as shape (shape)}
        <label class={["shape", { chosen: icon === shape }]}>
          <input class="sr" type="radio" name="shape" value={shape} bind:group={icon} />
          <DeviceArt {shape} on={icon === shape} />
          <span class="small">{shape === "mini" ? "Small box" : shape[0].toUpperCase() + shape.slice(1)}</span>
        </label>
      {/each}
    </fieldset>
    <label class="field">
      <span>Group</span>
      <input class="input" bind:value={group} placeholder="Such as Home or Work" maxlength="40" />
      <small>Leave it empty if you don't need groups.</small>
    </label>
    {#if problem}<p class="problem" role="alert">{problem}</p>{/if}
    <button class="button main" disabled={busy}>Save</button>
  </form>
{/if}

<style>
  .address { display: grid; grid-template-columns: 1fr 5.5rem; gap: 0.7rem; }
  summary { cursor: pointer; color: var(--accent); font-weight: 560; }
  .help { margin-top: 0.8rem; gap: 0.7rem; }
  .finger { overflow-wrap: anywhere; }
  .nodes { display: grid; grid-template-columns: repeat(auto-fill, minmax(11rem, 1fr)); gap: 0.6rem; }
  .node { display: grid; gap: 0.1rem; padding: 0.8rem 0.95rem; border-radius: var(--round-small); background: var(--raised); border: 1px solid var(--line); position: relative; overflow-wrap: anywhere; }
  .node:hover:not(:disabled) { border-color: var(--accent); }
  .node:disabled { opacity: 0.55; cursor: default; }
  .join { border-style: dashed; }
  .dot { position: absolute; top: 0.8rem; right: 0.8rem; width: 0.6rem; height: 0.6rem; border-radius: 50%; background: var(--line); }
  .dot.on { background: var(--lamp); }
  fieldset { border: 0; margin: 0; padding: 0; display: grid; grid-template-columns: repeat(auto-fit, minmax(4.8rem, 1fr)); gap: 0.5rem; }
  legend { font-weight: 560; font-size: 0.925rem; margin-bottom: 0.35rem; }
  .shape { display: grid; justify-items: center; text-align: center; padding: 0.5rem 0.3rem; border-radius: var(--round-small); border: 1.5px solid var(--line); cursor: pointer; overflow: hidden; }
  .shape.chosen { border-color: var(--accent); background: var(--accent-soft); }
  .shape:focus-within { outline: 2.5px solid var(--accent); outline-offset: 2px; }
</style>
