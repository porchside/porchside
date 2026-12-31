<script lang="ts">
  /** Rows of zeros and ones, for a phone's camera to read. */
  let { rows, label }: { rows: string[]; label: string } = $props();
  const path = $derived(
    rows.map((row, y) => [...row.matchAll(/1+/g)].map(({ index, 0: { length } }) => `M${index} ${y}h${length}v1h-${length}z`).join("")).join(""),
  );
</script>

<!-- Always dark on light, with some room around it, because cameras need that. -->
<svg viewBox="-3 -3 {rows.length + 6} {rows.length + 6}" role="img" aria-label={label} shape-rendering="crispEdges">
  <path d={path} />
</svg>

<style>
  svg { display: block; width: min(100%, 17rem); margin: 0 auto; border-radius: var(--round-small); background: #fff; fill: #10201b; }
</style>
