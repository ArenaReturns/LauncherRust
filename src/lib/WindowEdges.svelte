<script lang="ts">
  import { onMount } from 'svelte';
  import type { windowControls } from './launcher';

  type Controls = Pick<NonNullable<typeof windowControls>, 'startResizeDragging' | 'isMaximized'>;
  let { controls, onerror }: { controls: Controls; onerror: (error: unknown) => void } = $props();

  const edges = [
    'North',
    'South',
    'West',
    'East',
    'NorthWest',
    'NorthEast',
    'SouthWest',
    'SouthEast'
  ] as const;
  let maximized = $state(false);

  onMount(() => {
    let timer: number;
    async function sync() {
      maximized = await controls.isMaximized();
    }
    function resized() {
      window.clearTimeout(timer);
      timer = window.setTimeout(() => sync().catch(onerror), 100);
    }
    void sync().catch(onerror);
    window.addEventListener('resize', resized);
    return () => {
      window.removeEventListener('resize', resized);
      window.clearTimeout(timer);
    };
  });

  function resize(event: MouseEvent, edge: (typeof edges)[number]) {
    if (event.button !== 0) return;
    event.preventDefault();
    void controls.startResizeDragging(edge).catch(onerror);
  }
</script>

{#if !maximized}
  <div class="edges" aria-hidden="true">
    {#each edges as edge}
      <div role="presentation" class={edge} onmousedown={(event) => resize(event, edge)}></div>
    {/each}
  </div>
{/if}

<style>
  .edges {
    position: fixed;
    inset: 0;
    z-index: 5;
    pointer-events: none;
    --edge: 7px;
    --corner: 14px;
  }
  .edges > div {
    position: absolute;
    pointer-events: auto;
    touch-action: none;
    width: var(--corner);
    height: var(--corner);
  }
  .edges .North,
  .edges .South {
    width: 100%;
    height: var(--edge);
    cursor: ns-resize;
  }
  .edges .West,
  .edges .East {
    height: 100%;
    width: var(--edge);
    cursor: ew-resize;
  }
  .North,
  .NorthWest,
  .NorthEast {
    top: 0;
  }
  .South,
  .SouthWest,
  .SouthEast {
    bottom: 0;
  }
  .West,
  .NorthWest,
  .SouthWest {
    left: 0;
  }
  .East,
  .NorthEast,
  .SouthEast {
    right: 0;
  }
  .NorthWest,
  .SouthEast {
    cursor: nwse-resize;
  }
  .NorthEast,
  .SouthWest {
    cursor: nesw-resize;
  }
</style>
