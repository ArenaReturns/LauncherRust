<script lang="ts">
  let { size = 24 }: { size?: number } = $props();
</script>

<svg
  aria-hidden="true"
  width={size}
  height={size}
  viewBox="0 0 24 24"
  fill="none"
  stroke="currentColor"
  stroke-width="2"
  stroke-linecap="round"
  stroke-linejoin="round"
>
  <path d="M3 2h18v12l-4 4h-5l-4 4v-4H3Z" />
  <path d="M11 7v4m5-4v4" />
</svg>
