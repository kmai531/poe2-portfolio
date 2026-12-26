<script lang="ts">
  import { f } from '../fmt';
  let { v, d = 1 }: { v: number | null | undefined; d?: number } = $props();
</script>

{#if v == null || !isFinite(v)}—{:else}<span class={v >= 0 ? 'up' : 'down'}>{v >= 0 ? '+' : ''}{f(v, d)}%</span>{/if}
