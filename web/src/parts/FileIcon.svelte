<script lang="ts">
  import Archive from "@lucide/svelte/icons/file-archive";
  import File from "@lucide/svelte/icons/file";
  import FileText from "@lucide/svelte/icons/file-text";
  import Film from "@lucide/svelte/icons/film";
  import Folder from "@lucide/svelte/icons/folder";
  import Image from "@lucide/svelte/icons/image";
  import Music from "@lucide/svelte/icons/music";
  import { kindOf } from "../lib/format";

  let { name, folder }: { name: string; folder: boolean } = $props();
  const icons = { folder: Folder, image: Image, video: Film, audio: Music, text: FileText, archive: Archive, other: File };
  const kind = $derived(kindOf(name, folder));
  const Icon = $derived(icons[kind]);
</script>

<span class={kind}><Icon /></span>

<style>
  span { display: inline-grid; color: var(--muted); }
  span :global(svg) { width: 100%; height: 100%; stroke-width: 1.4; }
  .folder { color: var(--accent); }
  .folder :global(svg) { fill: var(--accent-soft); }
  .video, .image, .audio { color: var(--lamp); }
</style>
