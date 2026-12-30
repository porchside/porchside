<script lang="ts">
  import type { Media } from "../lib/api";

  let { item, title, note = "" }: { item: Media; title: string; note?: string } = $props();
  let broken = $state(false);
  // Films without a picture get a poster of their own, always the same one.
  const hue = $derived([...title].reduce((sum, letter) => (sum * 31 + letter.charCodeAt(0)) % 360, 7));
</script>

<span class="poster" style:--hue={hue}>
  {#if item.poster && !broken}
    <img src="/api/media/{item.id}/poster" alt="" loading="lazy" decoding="async" onerror={() => (broken = true)} />
  {:else}
    <span class="made" aria-hidden="true">
      <span class="sun"></span>
      <b>{title}</b>
      {#if note}<i>{note}</i>{/if}
    </span>
  {/if}
</span>

<style>
  .poster { display: block; aspect-ratio: 2 / 3; border-radius: 14px; overflow: hidden; background: var(--scene); container-type: inline-size; }
  img { width: 100%; height: 100%; object-fit: cover; }
  .made {
    position: relative; display: flex; flex-direction: column; justify-content: flex-end; gap: 0.2em; width: 100%; height: 100%; padding: 9cqw; overflow: hidden;
    color: #fff; background: linear-gradient(175deg, hsl(var(--hue) 32% 38%), hsl(calc(var(--hue) + 35) 42% 16%));
  }
  .sun { position: absolute; width: 72cqw; aspect-ratio: 1; border-radius: 50%; top: 14cqw; right: -18cqw; background: hsl(calc(var(--hue) + 40) 62% 62% / 0.55); }
  b { position: relative; font: 700 13cqw/1.05 var(--heading); letter-spacing: -0.02em; overflow-wrap: anywhere; display: -webkit-box; -webkit-line-clamp: 5; line-clamp: 5; -webkit-box-orient: vertical; overflow: hidden; }
  i { position: relative; font: 500 7.5cqw var(--body); opacity: 0.85; }
</style>
