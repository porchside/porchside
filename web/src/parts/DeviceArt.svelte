<script lang="ts" module>
  export const shapes = ["laptop", "desktop", "server", "mini", "phone"] as const;

  /** What to draw when nobody has chosen. */
  export const usual = (os: string) => (os === "macos" ? "laptop" : os === "windows" ? "desktop" : "server");
</script>

<script lang="ts">
  let { shape, on = true }: { shape: string; on?: boolean } = $props();
</script>

<svg viewBox="0 0 200 130" class={{ on }} aria-hidden="true">
  <ellipse class="glow" cx="100" cy="72" rx="92" ry="56" />
  <path class="ground" d="M14 116h172" />
  {#if shape === "laptop"}
    <rect class="body" x="52" y="34" width="96" height="66" rx="7" />
    <rect class="screen" x="58" y="40" width="84" height="54" rx="3" />
    <path class="body" d="M38 102h124l8 9a3 3 0 0 1-2 5H32a3 3 0 0 1-2-5z" />
    <path class="detail" d="M88 107h24" />
  {:else if shape === "desktop"}
    <rect class="body" x="34" y="28" width="94" height="64" rx="6" />
    <rect class="screen" x="40" y="34" width="82" height="52" rx="3" />
    <path class="body" d="M74 92h14l3 20h10v4H61v-4h10z" />
    <rect class="body" x="138" y="44" width="32" height="72" rx="5" />
    <circle class="light" cx="154" cy="56" r="3.5" />
    <path class="detail" d="M146 70h16M146 78h16" />
  {:else if shape === "mini"}
    <rect class="body" x="62" y="74" width="76" height="38" rx="9" />
    <path class="body" d="M72 112h56v4H72z" />
    <circle class="light" cx="78" cy="93" r="4.5" />
    <path class="detail" d="M94 93h12M112 93h12" />
  {:else if shape === "phone"}
    <rect class="body" x="76" y="26" width="48" height="90" rx="10" />
    <rect class="screen" x="81" y="31" width="38" height="80" rx="6" />
  {:else}
    <rect class="body" x="58" y="30" width="84" height="82" rx="8" />
    <path class="body" d="M66 112h12v4H66zM122 112h12v4h-12z" />
    {#each [38, 56, 74] as y (y)}
      <rect class="bay" x="66" {y} width="68" height="14" rx="3" />
      <circle class="light" cx="126" cy={y + 7} r="2.8" />
      <path class="detail" d="M73 {y + 7}h26" />
    {/each}
    <path class="detail" d="M66 100h68" />
  {/if}
</svg>

<style>
  svg { width: 100%; height: 100%; overflow: visible; }
  .glow { fill: var(--lamp-glow); filter: blur(16px); opacity: 0; transition: opacity 0.6s; }
  .ground { stroke: color-mix(in srgb, var(--ink) 18%, transparent); stroke-width: 2; stroke-linecap: round; }
  .body { fill: light-dark(#4b5d55, #3a4b44); }
  .bay { fill: light-dark(#3a4a43, #2a3732); }
  .screen { fill: light-dark(#36463f, #18211e); transition: fill 0.6s; }
  .light { fill: light-dark(#6d7f77, #55665f); transition: fill 0.6s; }
  .detail { stroke: light-dark(#7d8f87, #5d6f67); stroke-width: 2.5; stroke-linecap: round; fill: none; }
  .on .glow { opacity: 1; }
  .on .screen, .on .light { fill: var(--lamp); }
  svg:not(.on) { opacity: 0.55; }
</style>
