<script lang="ts">
  import ArrowLeft from "@lucide/svelte/icons/arrow-left";
  import Play from "@lucide/svelte/icons/play";
  import Search from "@lucide/svelte/icons/search";
  import { api, message, type Media } from "../lib/api";
  import { carryOn, finished, gather, label, watched, type Title } from "../lib/movies";
  import { session } from "../lib/session.svelte";
  import DeviceArt from "../parts/DeviceArt.svelte";
  import Poster from "../parts/Poster.svelte";

  let { show: showName }: { show: string } = $props();
  let items = $state<Media[] | null>(null);
  let problem = $state("");
  let words = $state("");
  let kind = $state<"all" | "films" | "shows">("all");

  api<Media[]>("GET", "/media").then((all) => (items = all)).catch((error) => (problem = message(error)));

  const all = $derived(gather(items ?? []));
  const started = $derived(carryOn(all.films, all.shows));
  const matches = (title: string) => words.toLowerCase().split(/\s+/).every((word) => title.toLowerCase().includes(word));
  const shown = $derived(
    [
      ...(kind === "shows" ? [] : all.films.map((film) => ({ title: film.title, film, show: null }))),
      ...(kind === "films" ? [] : all.shows.map((show) => ({ title: show.title, film: null, show }))),
    ]
      .filter((item) => matches(item.title))
      .sort((a, b) => a.title.localeCompare(b.title)),
  );
  const show = $derived(all.shows.find((item) => item.title === showName));
  const seasons = $derived([...new Set(show?.episodes.map((episode) => episode.copies[0].season!) ?? [])]);
  const under = (title: Title) => {
    const [item] = title.copies;
    if (!item.online) return `${item.device} is off`;
    // On its show's own page, an episode is already named by its number.
    if (item.episode !== null) return showName ? "" : label(item);
    return String(item.year ?? "");
  };
</script>

{#snippet bar(item: Media)}
  {#if finished(item)}
    <span class="seen">Watched</span>
  {:else if watched(item) > 0.01}
    <span class="progress"><span style:width="{watched(item) * 100}%"></span></span>
  {/if}
{/snippet}

{#snippet card(title: Title, name: string)}
  {const item = $derived(title.copies[0])}
  <a class={["card", { off: !item.online }]} href={item.online ? `/watch/${item.id}` : undefined} aria-disabled={!item.online}>
    <span class="cover">
      <Poster {item} title={title.title} note={item.episode === null ? String(item.year ?? "") : `S${item.season} E${item.episode}`} />
      {#if item.online}<span class="play"><Play /></span>{/if}
      {@render bar(item)}
    </span>
    <strong>{name}</strong>
    <span class="muted small">{under(title)}</span>
  </a>
{/snippet}

{#if problem}<p class="problem" role="alert">{problem}</p>{/if}

{#if showName}
  <a class="back muted" href="/movies"><ArrowLeft /> Movies</a>
  <h1>{showName}</h1>
  {#each seasons as season (season)}
    <section>
      <h2>Season {season}</h2>
      <div class="grid">
        {#each show!.episodes.filter((episode) => episode.copies[0].season === season) as episode (episode.key)}
          {@render card(episode, `Episode ${episode.copies[0].episode}`)}
        {/each}
      </div>
    </section>
  {:else}
    {#if items}<p class="muted">This show isn't in your library.</p>{/if}
  {/each}
{:else}
  <div class="page-head">
    <h1>Movies</h1>
    {#if items?.length}
      <div class="row">
        {#if all.films.length && all.shows.length}
          <div class="kinds" role="group" aria-label="Show only">
            {#each [["all", "All"], ["films", "Films"], ["shows", "Shows"]] as [value, name] (value)}
              <button aria-pressed={kind === value} onclick={() => (kind = value as typeof kind)}>{name}</button>
            {/each}
          </div>
        {/if}
        <label class="search">
          <Search /><span class="sr">Find a title</span>
          <input class="input" type="search" placeholder="Find a title" bind:value={words} />
        </label>
      </div>
    {/if}
  </div>

  {#if items && !items.length}
    <div class="empty">
      <div class="art"><DeviceArt shape="server" on={false} /></div>
      <h2>No movies yet</h2>
      {#if session.user?.is_admin}
        <p>Choose a folder with movies or shows on any of your devices. Subtitles next to them are found as well.</p>
        <a class="button main" href="/settings/libraries">Add a folder</a>
      {:else}
        <p>When someone shares movies with you, they appear here.</p>
      {/if}
    </div>
  {:else if items}
    {#if started.length && !words && kind === "all"}
      <section>
        <h2>Carry on watching</h2>
        <div class="strip">
          {#each started.slice(0, 12) as title (title.key)}{@render card(title, title.title)}{/each}
        </div>
      </section>
    {/if}
    <section>
      {#if started.length && !words && kind === "all"}<h2>Everything</h2>{/if}
      <div class="grid">
        {#each shown as item (item.film?.key ?? item.title)}
          {#if item.film}
            {@render card(item.film, item.title)}
          {:else if item.show}
            {const first = $derived(item.show.episodes.find((episode) => episode.copies[0].poster) ?? item.show.episodes[0])}
            <a class="card" href="/movies/{encodeURIComponent(item.title)}">
              <span class="cover"><Poster item={first.copies[0]} title={item.title} note="Show" /></span>
              <strong>{item.title}</strong>
              <span class="muted small">{item.show.episodes.length} {item.show.episodes.length === 1 ? "episode" : "episodes"}</span>
            </a>
          {/if}
        {:else}
          <p class="muted">Nothing matches “{words}”.</p>
        {/each}
      </div>
    </section>
  {/if}
{/if}

<style>
  section { display: grid; gap: 0.9rem; min-width: 0; }
  .back { display: inline-flex; align-items: center; gap: 0.4rem; justify-self: start; font-weight: 560; }
  .back :global(svg) { width: 1.1rem; }
  .grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(10.5rem, 1fr)); gap: 1.4rem 1.1rem; }
  .strip { display: grid; grid-auto-flow: column; grid-auto-columns: 10.5rem; gap: 1.1rem; overflow-x: auto; padding: 0.3rem 0.3rem 0.8rem; margin: -0.3rem; scroll-snap-type: x proximity; scroll-padding-inline: 0.3rem; }
  .strip .card { scroll-snap-align: start; }
  .card { display: grid; gap: 0.05rem; align-content: start; }
  .card .small { text-wrap: balance; }
  .card.off { cursor: default; }
  .card.off .cover { opacity: 0.45; filter: saturate(0.4); }
  .card strong { font-weight: 580; line-height: 1.3; margin-top: 0.55rem; overflow-wrap: anywhere; }
  .cover { position: relative; display: block; transition: transform 0.18s; }
  .card:not(.off):hover .cover { transform: translateY(-4px); }
  .play { position: absolute; inset: 0; display: grid; place-items: center; opacity: 0; transition: opacity 0.15s; border-radius: 14px; background: rgb(8 18 14 / 0.4); }
  .play :global(svg) { width: 3.4rem; height: 3.4rem; padding: 0.95rem; border-radius: 50%; background: #ffc04d; color: #16211d; fill: currentColor; }
  .card:hover .play, .card:focus-visible .play { opacity: 1; }
  .progress { position: absolute; inset: auto 0.6rem 0.6rem; height: 5px; border-radius: 3px; background: rgb(0 0 0 / 0.55); overflow: hidden; }
  .cover:has(.progress) :global(.made) { padding-bottom: 1.5rem; }
  .progress span { display: block; height: 100%; background: #ffc04d; }
  .seen { position: absolute; top: 0.6rem; left: 0.6rem; font-size: 0.78rem; font-weight: 600; padding: 0.15rem 0.6rem; border-radius: 999px; background: rgb(8 18 14 / 0.75); color: #fff; }
  .kinds { display: flex; padding: 0.22rem; border-radius: 999px; background: var(--surface); border: 1px solid var(--line); }
  .kinds button { padding: 0.35rem 0.95rem; border-radius: 999px; font-weight: 560; color: var(--muted); }
  .kinds button[aria-pressed="true"] { background: var(--accent-soft); color: var(--ink); }
  .search { position: relative; }
  .search :global(svg) { position: absolute; left: 0.8rem; inset-block: 0; margin-block: auto; width: 1.15rem; height: 1.15rem; color: var(--muted); }
  .search .input { padding-left: 2.4rem; }
  .art { width: 11rem; }
  @media (max-width: 640px) {
    .grid { grid-template-columns: repeat(3, 1fr); gap: 1rem 0.7rem; }
    .strip { grid-auto-columns: 7.4rem; gap: 0.7rem; }
    .card { font-size: 0.92rem; }
    .play { display: none; }
    .search { flex: 1; }
    .page-head .row { width: 100%; }
  }
</style>
