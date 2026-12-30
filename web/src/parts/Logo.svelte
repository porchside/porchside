<script lang="ts">
  let { large = false }: { large?: boolean } = $props();
</script>

<span class={{ large }}>
  <svg viewBox="0 0 48 48" aria-hidden="true">
    <path d="M6 21 24 7l18 14M11 24v16M37 24v16M6 40h36" />
    <circle cx="24" cy="26" r="5" />
  </svg>
  Porchside
</span>

<style>
  span { display: inline-flex; align-items: center; gap: 0.5rem; font: 680 1.2rem/1 var(--heading); letter-spacing: -0.03em; }
  svg { width: 1.75rem; height: 1.75rem; }
  path { fill: none; stroke: var(--accent); stroke-width: 4; stroke-linecap: round; stroke-linejoin: round; }
  circle { fill: var(--lamp); }
  .large { font-size: 1.7rem; }
  .large svg { width: 2.6rem; height: 2.6rem; }
</style>
