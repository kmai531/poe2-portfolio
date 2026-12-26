<script lang="ts">
  let { src }: { src: string | null | undefined } = $props();
</script>

{#if src && /^https:\/\//.test(src)}
  <img class="ico" {src} alt="" loading="lazy" />
{:else}
  <span class="ico ph"></span>
{/if}
