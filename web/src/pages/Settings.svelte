<script lang="ts">
  import Bot from "@lucide/svelte/icons/bot";
  import Clapperboard from "@lucide/svelte/icons/clapperboard";
  import KeyRound from "@lucide/svelte/icons/key-round";
  import Network from "@lucide/svelte/icons/network";
  import Plus from "@lucide/svelte/icons/plus";
  import Phone from "@lucide/svelte/icons/smartphone";
  import Tv from "@lucide/svelte/icons/tv";
  import Refresh from "@lucide/svelte/icons/refresh-cw";
  import Share from "@lucide/svelte/icons/users";
  import Trash from "@lucide/svelte/icons/trash-2";
  import User from "@lucide/svelte/icons/circle-user-round";
  import Users from "@lucide/svelte/icons/users-round";
  import { api, message, type Device, type Library, type Network as NetworkInfo, type User as Person } from "../lib/api";
  import { date } from "../lib/format";
  import { session, setTheme, theme, toast } from "../lib/session.svelte";
  import AddPhone from "../parts/AddPhone.svelte";
  import Command from "../parts/Command.svelte";
  import Confirm from "../parts/Confirm.svelte";
  import Dialog from "../parts/Dialog.svelte";
  import FolderPicker from "../parts/FolderPicker.svelte";
  import JoinNetwork from "../parts/JoinNetwork.svelte";
  import LinkTv from "../parts/LinkTv.svelte";

  let { section }: { section: string } = $props();
  const admin = $derived(!!session.user?.is_admin);
  let network = $state<NetworkInfo | null>(null);
  const sections = $derived([
    { path: "", name: "You", icon: User, shown: true },
    { path: "places", name: "Phones and TVs", icon: Phone, shown: true },
    { path: "people", name: "People", icon: Users, shown: admin },
    { path: "libraries", name: "Movies", icon: Clapperboard, shown: admin },
    { path: "network", name: "Network", icon: Network, shown: admin && !!network?.enabled },
    { path: "assistant", name: "AI assistant", icon: Bot, shown: true },
  ]);

  let people = $state<Person[]>([]);
  let libraries = $state<Library[]>([]);
  let devices = $state<Device[]>([]);
  type Token = { id: number; name: string; created_at: number; used_at: number | null };
  let tokens = $state<Token[]>([]);
  type Place = { id: number; name: string; created_at: number; used_at: number; this: boolean };
  let places = $state<Place[]>([]);
  let dialog = $state<"" | "phone" | "tv" | "key" | "person" | "library" | "share" | "token" | "join">("");
  let removing = $state<{ title: string; text: string; action?: string; run: () => Promise<unknown> } | null>(null);
  let busy = $state(false);
  let problem = $state("");
  let passwords = $state({ current: "", next: "" });
  let person = $state({ name: "", password: "", is_admin: false });
  let library = $state({ device_id: 0, path: "", name: "", kind: "movies" });
  let sharing = $state({ id: 0, name: "", everyone: false, people: [] as number[] });
  let scanning = $state(0);
  let tokenName = $state("");
  let token = $state("");
  const mcp = `${location.origin}/mcp`;

  async function load() {
    try {
      [tokens, places] = await Promise.all([api<Token[]>("GET", "/tokens"), api<Place[]>("GET", "/sessions")]);
      if (!admin) return;
      [people, libraries, devices, network] = await Promise.all([
        api<Person[]>("GET", "/users"),
        api<Library[]>("GET", "/libraries"),
        api<Device[]>("GET", "/devices"),
        api<NetworkInfo>("GET", "/network"),
      ]);
    } catch (error) {
      toast(message(error), true);
    }
  }
  void load();

  function open(which: typeof dialog) {
    problem = "";
    dialog = which;
  }

  async function attempt(event: SubmitEvent, work: () => Promise<void>) {
    event.preventDefault();
    busy = true;
    problem = "";
    try {
      await work();
      await load();
    } catch (error) {
      problem = message(error);
    }
    busy = false;
  }

  async function signOut() {
    await api("POST", "/logout").catch(() => {});
    session.user = null;
  }

  async function scan(item: Library) {
    scanning = item.id;
    try {
      const found = await api<{ items: number }>("POST", `/libraries/${item.id}/scan`);
      toast(`${item.name}: ${found.items} found`);
      await load();
    } catch (error) {
      toast(message(error), true);
    }
    scanning = 0;
  }

  async function replaceKey() {
    const { old_key_left_on: left } = await api<{ old_key_left_on: string[] }>("POST", "/key");
    if (left.length) toast(`The new key works, but the old one couldn't be removed from ${left.join(", ")}.`, true);
    else toast("Every device has the new key");
  }

  async function openSharing(item: Library) {
    try {
      const now = await api<{ everyone: boolean; people: number[] }>("GET", `/libraries/${item.id}/sharing`);
      sharing = { id: item.id, name: item.name, ...now };
      open("share");
    } catch (error) {
      toast(message(error), true);
    }
  }
  const others = $derived(people.filter((someone) => someone.id !== session.user?.id));
</script>

<h1>Settings</h1>
<div class="layout">
  <nav aria-label="Settings">
    {#each sections.filter((item) => item.shown) as item (item.path)}
      <a href="/settings{item.path && `/${item.path}`}" class={{ here: section === item.path }} aria-current={section === item.path ? "page" : undefined}>
        <item.icon /> {item.name}
      </a>
    {/each}
  </nav>

  <div class="content">
    {#if section === "people" && admin}
      <div class="page-head">
        <h2>People</h2>
        <button class="button main" onclick={() => { person = { name: "", password: "", is_admin: false }; open("person"); }}><Plus /> Add someone</button>
      </div>
      <p class="muted">Each person has their own account. Choose what they can use from a device's page.</p>
      <div class="cards">
        {#each people as someone (someone.id)}
          <div class="card">
            <span class="initial" aria-hidden="true">{someone.name[0].toUpperCase()}</span>
            <div>
              <strong>{someone.name}</strong>
              <span class="muted small">{someone.is_admin ? "Admin" : "Member"}{someone.id === session.user?.id ? ", you" : ""}</span>
            </div>
            {#if someone.id !== session.user?.id}
              <button class="icon-button" aria-label="Remove {someone.name}" onclick={() => (removing = {
                title: `Remove ${someone.name}?`,
                text: "They are signed out everywhere and lose their access and watching history.",
                run: () => api("DELETE", `/users/${someone.id}`),
              })}><Trash /></button>
            {/if}
          </div>
        {/each}
      </div>
    {:else if section === "libraries" && admin}
      <div class="page-head">
        <h2>Movies</h2>
        {#if devices.length}
          <button class="button main" onclick={() => { library = { device_id: devices.find((device) => device.online)?.id ?? 0, path: "", name: "", kind: "movies" }; open("library"); }}><Plus /> Add a folder</button>
        {/if}
      </div>
      <p class="muted">Folders with movies or shows, on any device. Only you can see a new one until you share it.</p>
      <div class="cards">
        {#each libraries as item (item.id)}
          <div class="card tall">
            <div>
              <strong>{item.name}</strong>
              <span class="muted small">{item.items} {item.kind === "shows" ? "episodes" : "movies"} on {item.device}</span>
              <span class="muted small mono path">{item.path}</span>
            </div>
            <div class="row">
              <button class="button" disabled={scanning > 0} onclick={() => scan(item)}><Refresh /> {scanning === item.id ? "Scanning…" : "Scan"}</button>
              <button class="button" onclick={() => openSharing(item)}><Share /> Share</button>
              <button class="icon-button" aria-label="Remove {item.name}" onclick={() => (removing = {
                title: `Remove ${item.name}?`,
                text: "It disappears from Movies for everyone. The files on the device aren't touched.",
                run: () => api("DELETE", `/libraries/${item.id}`),
              })}><Trash /></button>
            </div>
          </div>
        {:else}
          <div class="empty"><p>{devices.length ? "No folders added yet." : "Add a device first, then choose a folder on it."}</p></div>
        {/each}
      </div>
    {:else if section === "network" && admin && network}
      <div class="page-head">
        <h2>Network</h2>
        <button class="button main" onclick={() => open("join")}><Plus /> Connect a computer</button>
      </div>
      <p class="muted">Computers and phones on your private network at <span class="mono">{network.address}</span>.</p>
      <div class="cards">
        {#each network.nodes as node (node.address)}
          <div class="card">
            <span class={["lamp", { on: node.online }]}></span>
            <div>
              <strong>{node.name}</strong>
              <span class="muted small mono">{node.address}</span>
            </div>
            <span class="muted small">{node.online ? "On" : "Off"}</span>
          </div>
        {/each}
      </div>
    {:else if section === "places"}
      <div class="page-head">
        <h2>Phones and TVs</h2>
        <div class="row">
          <button class="button main" onclick={() => open("phone")}><Phone /> Add a phone</button>
          <button class="button" onclick={() => open("tv")}><Tv /> Add a TV</button>
        </div>
      </div>
      <p class="muted">Everywhere you're signed in. Sign out what you don't have any more.</p>
      <div class="cards">
        {#each places as place (place.id)}
          <div class="card">
            <div>
              <strong>{place.name || "A browser"}</strong>
              <span class="muted small">{place.this ? "This one" : place.used_at ? `Last used ${date(place.used_at)}` : ""}</span>
            </div>
            {#if !place.this}
              <button class="icon-button" aria-label="Sign out {place.name || "this browser"}" onclick={() => (removing = {
                title: `Sign out ${place.name || "this browser"}?`, text: "Whoever uses it has to sign in again.", action: "Sign out", run: () => api("DELETE", `/sessions/${place.id}`),
              })}><Trash /></button>
            {/if}
          </div>
        {/each}
      </div>
    {:else if section === "assistant"}
      <div class="page-head">
        <h2>AI assistant</h2>
        <button class="button main" onclick={() => { tokenName = ""; token = ""; open("token"); }}><Plus /> Connect one</button>
      </div>
      <p class="muted">
        Lets an assistant such as Claude look at your devices, files and movies. It can only read, and only what you can open yourself.
        What it reads is sent to the company that runs the assistant.
      </p>
      <div class="cards">
        {#each tokens as item (item.id)}
          <div class="card">
            <div>
              <strong>{item.name}</strong>
              <span class="muted small">{item.used_at ? `Last used ${date(item.used_at)}` : "Not used yet"}</span>
            </div>
            <button class="icon-button" aria-label="Remove {item.name}" onclick={() => (removing = {
              title: `Disconnect ${item.name}?`, text: "It can't use Porchside any more.", run: () => api("DELETE", `/tokens/${item.id}`),
            })}><Trash /></button>
          </div>
        {/each}
      </div>
    {:else}
      <h2>You</h2>
      <div class="panel form">
        <h3>Appearance</h3>
        <div class="themes" role="group" aria-label="Appearance">
          {#each [["auto", "Automatic"], ["light", "Light"], ["dark", "Dark"]] as [value, name] (value)}
            <button aria-pressed={theme.value === value} onclick={() => setTheme(value as typeof theme.value)}>{name}</button>
          {/each}
        </div>
      </div>
      <form class="panel form" onsubmit={(event) => attempt(event, async () => {
        await api("PUT", "/password", passwords);
        passwords = { current: "", next: "" };
        toast("Your password was changed");
      })}>
        <h3>Change your password</h3>
        <input class="sr" type="text" autocomplete="username" value={session.user?.name} readonly tabindex="-1" aria-hidden="true" />
        <label class="field"><span>Current password</span><input class="input" type="password" bind:value={passwords.current} required autocomplete="current-password" /></label>
        <label class="field">
          <span>New password</span>
          <input class="input" type="password" bind:value={passwords.next} required minlength="10" autocomplete="new-password" />
          <small>At least 10 characters. Your other browsers are signed out, and your assistants are disconnected.</small>
        </label>
        {#if problem && !dialog}<p class="problem" role="alert">{problem}</p>{/if}
        <button class="button" disabled={busy}>Change password</button>
      </form>
      {#if admin}
        <div class="panel form">
          <h3>Porchside's key</h3>
          <p class="muted">Porchside signs in to every device with its own key, which is also in your backups. If someone else may have seen a backup, replace it.</p>
          <button class="button" onclick={() => open("key")}><KeyRound /> Replace the key</button>
        </div>
      {/if}
      <div class="row spread">
        <button class="button" onclick={signOut}>Sign out</button>
        <span class="muted small">Porchside {session.version}</span>
      </div>
    {/if}
  </div>
</div>

{#if removing}
  <Confirm title={removing.title} text={removing.text} action={removing.action ?? "Remove"} onclose={() => (removing = null)}
    run={async () => { await removing!.run(); await load(); }} />
{/if}

{#if dialog === "key"}
  <Confirm title="Replace Porchside's key?" action="Replace it" onclose={() => (dialog = "")}
    text="Every device has to be on. Each gets the new key, and the old one stops working everywhere." run={replaceKey} />
{:else if dialog === "person"}
  <Dialog title="Add someone" onclose={() => (dialog = "")}>
    <form class="form" onsubmit={(event) => attempt(event, async () => { await api("POST", "/users", person); dialog = ""; })}>
      <label class="field"><span>Name</span><input class="input" bind:value={person.name} required maxlength="40" autocomplete="off" /></label>
      <label class="field">
        <span>First password</span>
        <input class="input" bind:value={person.password} required minlength="10" autocomplete="off" spellcheck="false" />
        <small>At least 10 characters. Tell them, and they can change it in Settings.</small>
      </label>
      <label class="check"><input type="checkbox" bind:checked={person.is_admin} /> Admin: can use every device and change everything</label>
      {#if problem}<p class="problem" role="alert">{problem}</p>{/if}
      <button class="button main" disabled={busy}>Add</button>
    </form>
  </Dialog>
{:else if dialog === "library"}
  <Dialog title="Add a folder" wide onclose={() => (dialog = "")}>
    <form class="form" onsubmit={(event) => attempt(event, async () => {
      const added = await api<Library>("POST", "/libraries", library);
      dialog = "";
      toast(`${added.items} found in ${added.name}`);
    })}>
      <div class="pair">
        <label class="field">
          <span>Device</span>
          <select class="input" bind:value={library.device_id}>
            {#each devices as device (device.id)}<option value={device.id} disabled={!device.online}>{device.name}{device.online ? "" : " (off)"}</option>{/each}
          </select>
        </label>
        <label class="field">
          <span>What's in it</span>
          <select class="input" bind:value={library.kind}><option value="movies">Movies</option><option value="shows">Shows</option></select>
        </label>
      </div>
      {#if library.device_id}<FolderPicker device={library.device_id} bind:path={library.path} />{/if}
      <label class="field"><span>Name</span><input class="input" bind:value={library.name} placeholder="The folder's own name" maxlength="40" /></label>
      {#if problem}<p class="problem" role="alert">{problem}</p>{/if}
      <button class="button main" disabled={busy || !library.path}>{busy ? "Looking for movies…" : "Add this folder"}</button>
    </form>
  </Dialog>
{:else if dialog === "share"}
  <Dialog title="Share {sharing.name}" onclose={() => (dialog = "")}>
    <form class="form" onsubmit={(event) => attempt(event, async () => {
      await api("PUT", `/libraries/${sharing.id}/sharing`, { everyone: sharing.everyone, people: sharing.people });
      dialog = "";
      toast("Saved");
    })}>
      <p class="muted">People can watch what's in it. They can't see or change the device's other files.</p>
      <label class="check"><input type="checkbox" bind:checked={sharing.everyone} /> Everyone with an account</label>
      {#if !sharing.everyone}
        {#each others as someone (someone.id)}
          <label class="check"><input type="checkbox" value={someone.id} bind:group={sharing.people} /> {someone.name}</label>
        {/each}
      {/if}
      {#if problem}<p class="problem" role="alert">{problem}</p>{/if}
      <button class="button main" disabled={busy}>Save</button>
    </form>
  </Dialog>
{:else if dialog === "token"}
  <Dialog title="Connect an assistant" wide onclose={() => { dialog = ""; token = ""; }}>
    {#if token}
      <div class="form">
        <p>Copy this now. The token is only shown once.</p>
        <div class="field"><span>For Claude Code</span><Command text={`claude mcp add --transport http porchside ${mcp} --header "Authorization: Bearer ${token}"`} /></div>
        <div class="field"><span>For other apps, the address</span><Command text={mcp} /></div>
        <div class="field"><span>And the token</span><Command text={token} /></div>
        <button class="button main" onclick={() => { dialog = ""; token = ""; }}>Done</button>
      </div>
    {:else}
      <form class="form" onsubmit={(event) => attempt(event, async () => { token = (await api<{ token: string }>("POST", "/tokens", { name: tokenName })).token; })}>
        <label class="field"><span>Name</span><input class="input" bind:value={tokenName} required maxlength="40" placeholder="Such as Claude on my laptop" /></label>
        {#if problem}<p class="problem" role="alert">{problem}</p>{/if}
        <button class="button main" disabled={busy}>Create a token</button>
      </form>
    {/if}
  </Dialog>
{:else if dialog === "phone"}
  <Dialog title="Add a phone" onclose={() => { dialog = ""; void load(); }}>
    <AddPhone ondone={() => { dialog = ""; void load(); }} />
  </Dialog>
{:else if dialog === "tv"}
  <Dialog title="Add a TV" onclose={() => { dialog = ""; void load(); }}>
    <LinkTv ondone={() => { dialog = ""; void load(); }} />
  </Dialog>
{:else if dialog === "join"}
  <Dialog title="Connect a computer" wide onclose={() => { dialog = ""; void load(); }}>
    <JoinNetwork onjoined={() => { dialog = ""; void load(); }} />
  </Dialog>
{/if}

<style>
  .layout { display: grid; grid-template-columns: 13rem minmax(0, 1fr); gap: 2.5rem; align-items: start; }
  nav { display: grid; gap: 0.2rem; }
  nav a { display: flex; align-items: center; gap: 0.7rem; padding: 0.6rem 0.9rem; border-radius: var(--round-small); font-weight: 560; color: var(--muted); }
  nav a:hover { background: var(--surface); color: var(--ink); }
  nav a.here { background: var(--accent-soft); color: var(--ink); }
  nav :global(svg) { width: 1.2rem; height: 1.2rem; flex: none; }
  .content { display: grid; gap: 1.1rem; }
  .content > p { max-width: 62ch; }
  .cards { display: grid; grid-template-columns: repeat(auto-fill, minmax(17rem, 1fr)); gap: 0.9rem; }
  .cards .empty { grid-column: 1 / -1; }
  .card { display: flex; align-items: center; gap: 0.9rem; padding: 1rem 1.1rem; border-radius: var(--round); background: var(--surface); border: 1px solid var(--line); }
  .card > div:first-of-type { flex: 1; min-width: 0; display: grid; }
  .card strong { font: 600 1.08rem var(--heading); overflow-wrap: anywhere; }
  .card.tall { flex-direction: column; align-items: stretch; gap: 1rem; }
  .path { overflow-wrap: anywhere; }
  .initial { display: grid; place-items: center; width: 2.7rem; height: 2.7rem; flex: none; border-radius: 50%; background: var(--accent-soft); color: var(--accent); font: 650 1.2rem var(--heading); }
  .lamp { width: 0.8rem; height: 0.8rem; border-radius: 50%; background: var(--line); flex: none; }
  .lamp.on { background: var(--lamp); box-shadow: 0 0 0 5px var(--lamp-glow); }
  .panel { max-width: 34rem; }
  .content > .row { max-width: 34rem; }
  .themes { display: grid; grid-template-columns: repeat(3, 1fr); gap: 0.5rem; }
  .themes button { padding: 0.75rem 0.4rem; border-radius: var(--round-small); border: 1.5px solid var(--line); text-align: center; font-weight: 540; }
  .themes button[aria-pressed="true"] { border-color: var(--accent); background: var(--accent-soft); }
  .pair { display: grid; grid-template-columns: 1fr 1fr; gap: 0.8rem; }
  @media (max-width: 760px) {
    .layout { grid-template-columns: minmax(0, 1fr); gap: 1.4rem; }
    nav { display: flex; overflow-x: auto; margin: 0 -1rem; padding: 0 1rem; scrollbar-width: none; }
    nav a { white-space: nowrap; background: var(--surface); }
  }
</style>
