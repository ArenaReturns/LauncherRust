<script lang="ts">
  import { Twitch, Users, RotateCw, ArrowUpRight, Radio } from './icons';
  import { launcher, type Link, type Stream } from './launcher';

  let {
    active,
    open,
    onCount
  }: {
    active: boolean;
    open: (target: Link) => void;
    onCount: (count: number) => void;
  } = $props();
  let streams = $state.raw<Stream[]>([]);
  let selected = $state<string>();
  let loading = $state(false);
  let failed = $state(false);
  let checkedAt = $state(0);
  let previewMinute = $state(0);
  const featured = $derived(streams.find((s) => s.user_login === selected) ?? streams[0]);
  const viewers = $derived(streams.reduce((sum, stream) => sum + stream.viewer_count, 0));
  const numbers = new Intl.NumberFormat('fr-FR');

  async function refresh() {
    if (loading) return;
    loading = true;
    try {
      streams = await launcher.streams();
      // Twitch keeps the same thumbnail URL throughout a broadcast.
      previewMinute = Math.floor(Date.now() / 60_000);
      if (!streams.some((s) => s.user_login === selected)) selected = undefined;
      failed = false;
    } catch {
      failed = true;
    } finally {
      onCount(failed ? 0 : streams.length);
      checkedAt = Date.now();
      loading = false;
    }
  }

  // One timer for both tabs. A manual refresh also resets the countdown.
  $effect(() => {
    if (loading) return;
    const delay = Math.max(0, checkedAt + 60_000 - Date.now());
    const timer = setTimeout(refresh, delay);
    return () => clearTimeout(timer);
  });

  function preview(stream: Stream, width: number) {
    const url = stream.thumbnail_url;
    if (typeof url !== 'string' || !url.startsWith('https://static-cdn.jtvnw.net/')) return;
    const src = url.replace('{width}', String(width)).replace('{height}', String((width * 9) / 16));
    return src + (src.includes('?') ? '&' : '?') + 'v=' + previewMinute;
  }
</script>

{#snippet thumbnail(stream: Stream, width: number)}
  {@const src = preview(stream, width)}
  {#if active && src}
    <img
      {src}
      alt=""
      draggable="false"
      loading="lazy"
      referrerpolicy="no-referrer"
      onload={(e) => e.currentTarget.classList.remove('unavailable')}
      onerror={(e) => e.currentTarget.classList.add('unavailable')}
    />
  {/if}
{/snippet}

{#snippet reload()}
  <button class="reload" disabled={loading} onclick={refresh}>
    <span class:spin={loading}><RotateCw size={16} /></span>Actualiser
  </button>
{/snippet}

<section class="streams" hidden={!active} class:live={!!featured} aria-label="Arena Returns sur Twitch">
  {#if featured}
    <header>
      <h1><Twitch /> En direct sur Twitch</h1>
      <span class="summary" aria-live="polite">
        {#if failed}
          Actualisation impossible · Derniers directs connus
        {:else}
          {streams.length}
          {streams.length > 1 ? 'chaînes' : 'chaîne'} ·
          {numbers.format(viewers)}
          {viewers > 1 ? 'spectateurs' : 'spectateur'}
        {/if}
      </span>
      {@render reload()}
    </header>
    <div class="stage">
      <button
        class="feature"
        aria-label={`Regarder ${featured.user_name} sur Twitch`}
        onclick={() => open(`twitch:${featured.user_login}`)}
      >
        {@render thumbnail(featured, 1280)}
        <span class="stats">
          <span class="badge"><Radio size={16} /> En direct</span>
          <span><Users size={15} />{numbers.format(featured.viewer_count)}</span>
          {#if featured.language}<span>{featured.language}</span>{/if}
        </span>
        <span class="caption">
          <strong>{featured.user_name}</strong>
          <span class="title">{featured.title}</span>
          <span class="watch"><Twitch size={18} /> Regarder sur Twitch <ArrowUpRight size={18} /></span>
        </span>
      </button>
      {#if streams.length > 1}
        <div class="channels" role="group" aria-label="Choisir une chaîne">
          {#each streams as stream (stream.user_login)}
            <button aria-pressed={stream === featured} onclick={() => (selected = stream.user_login)}>
              <span class="mini">{@render thumbnail(stream, 240)}</span>
              <span class="channel">
                <strong>{stream.user_name}</strong>
                <span class="title">{stream.title}</span>
                <span class="count">
                  <Users size={13} />
                  {numbers.format(stream.viewer_count)}
                  {stream.language ?? ''}
                </span>
              </span>
            </button>
          {/each}
        </div>
      {/if}
    </div>
  {:else}
    <div class="idle">
      <div class="brand"><Twitch size={25} /> Arena Returns sur Twitch</div>
      <h1 aria-live="polite">
        {#if !checkedAt}Recherche de directs…
        {:else if failed}Directs indisponibles
        {:else}Aucun direct en cours{/if}
      </h1>
      <p>
        {failed
          ? 'Impossible de récupérer les chaînes pour le moment. Réessaie dans un instant.'
          : 'Retrouve ici les joueurs qui diffusent leurs combats sur Arena Returns.'}
      </p>
      <div class="tools">{@render reload()}<span>Actualisation auto chaque minute</span></div>
    </div>
  {/if}
</section>

<style>
  .streams {
    --violet: #d3b3ff;
    flex: 1;
    min-height: 0;
    padding: clamp(16px, 3.6vh, 48px) var(--frame) 0;
    isolation: isolate;
    overflow: auto;
  }
  .streams:not([hidden]) {
    display: flex;
    flex-direction: column;
  }
  .streams::before {
    content: '';
    position: absolute;
    inset: 0;
    z-index: -1;
    background:
      linear-gradient(90deg, #180f1f 0%, #211128 29%, #24122be6 38%, transparent 68%),
      linear-gradient(#1b102776, transparent 50%, #180e21cc),
      url('/background.jpg') calc(50% + 24vw) center / cover no-repeat;
  }
  .live::before {
    background:
      linear-gradient(115deg, #1d1025ee, #160e1bdd 58%, #140e19f5),
      url('/background.jpg') center / cover;
  }
  .idle {
    margin: auto 0 auto 3vw;
    max-width: 41vw;
  }
  .brand,
  .tools,
  header,
  h1,
  .stats,
  .stats span,
  .watch,
  .count {
    display: flex;
    align-items: center;
    gap: 10px;
  }
  .brand {
    color: var(--violet);
    font-size: clamp(12px, 1.18vw, 18px);
    font-weight: 900;
    text-transform: uppercase;
    letter-spacing: 0.12em;
  }
  .brand::after {
    content: '';
    width: 9vw;
    height: 1px;
    background: linear-gradient(90deg, #c59df2, transparent);
  }
  h1 {
    font:
      700 clamp(21px, 2.2vw, 38px) Arena,
      serif;
    margin: 0;
  }
  .idle h1 {
    margin: 2.6vh 0 1.8vh;
    font-size: clamp(36px, min(4.6vw, 7.6vh), 86px);
    line-height: 1.05;
    text-shadow: 0 3px 12px #160d1e;
    text-wrap: balance;
  }
  p {
    margin: 0 0 4vh;
    font-weight: 600;
    font-size: clamp(15px, 1.5vw, 24px);
    line-height: 1.5;
    color: #eadde8;
    max-width: 36ch;
  }
  .tools {
    gap: 16px;
  }
  .tools > span,
  .summary {
    font-size: 14px;
    font-weight: 650;
    color: #cebecf;
  }
  .tools > span {
    max-width: 19ch;
    text-wrap: balance;
  }
  .reload {
    flex: none;
    color: #f1e4ff;
    border: 1px solid #c697ef8f;
    background: linear-gradient(#67447e77, #3c254e77);
    padding: 9px 16px;
    border-radius: 8px;
    font-size: 14px;
  }
  .reload span {
    display: flex;
  }
  .reload:hover:not(:disabled) {
    color: white;
    background-color: #543573;
  }
  header {
    gap: 2vw;
    margin-bottom: 2.6vh;
  }
  h1 :global(svg) {
    color: var(--violet);
    width: 1.15em;
    height: 1.15em;
  }
  header .reload {
    margin-left: auto;
  }
  .stage {
    display: flex;
    gap: 2vw;
    flex: 1;
    min-height: 225px;
  }
  .feature,
  .mini {
    position: relative;
    overflow: hidden;
    background: #261b24 url('/background.jpg') center / cover;
    border-radius: 12px;
  }
  img {
    width: 100%;
    height: 100%;
    position: absolute;
    inset: 0;
    object-fit: cover;
  }
  img:global(.unavailable) {
    opacity: 0;
  }
  .feature {
    flex: 1;
    min-width: 0;
    border: 1px solid #ffc67bba;
    box-shadow: 0 5px 25px #0e071080;
    flex-direction: column;
    align-items: stretch;
    justify-content: space-between;
    text-align: left;
    padding: clamp(14px, min(2vw, 3.2vh), 38px);
  }
  .feature::after {
    content: '';
    position: absolute;
    inset: 0;
    background: linear-gradient(transparent 25%, #120916b8 72%, #100916fa);
  }
  .feature:hover {
    color: var(--cream);
    border-color: var(--gold);
  }
  .stats,
  .caption {
    position: relative;
    z-index: 1;
  }
  .stats span {
    background: #130d19d9;
    font-size: 13px;
    text-transform: uppercase;
    gap: 6px;
    color: white;
    border-radius: 6px;
    padding: 5px 10px;
  }
  .stats .badge {
    background: #b51c40;
    font-weight: 900;
  }
  .caption strong,
  .channel strong,
  .channel .title {
    display: block;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .caption strong {
    font-size: clamp(24px, min(3vw, 5vh), 54px);
    font-weight: 900;
  }
  .caption .title {
    display: -webkit-box;
    -webkit-box-orient: vertical;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    overflow: hidden;
    overflow-wrap: anywhere;
    color: #fff3ef;
    font-weight: 600;
    font-size: clamp(15px, min(1.5vw, 2.6vh), 26px);
  }
  .watch {
    width: fit-content;
    border: 1px solid #e4c4ff88;
    background: linear-gradient(#9855e5, #7029be);
    border-radius: 8px;
    margin-top: 2vh;
    padding: 10px 16px;
    color: white;
    font-size: 15px;
    font-weight: 800;
  }
  .feature:hover .watch {
    filter: brightness(1.16);
  }
  .channels {
    width: var(--column);
    overflow: auto;
    scrollbar-width: thin;
    scrollbar-color: #9975b787 transparent;
  }
  .channels button {
    display: flex;
    width: 100%;
    justify-content: flex-start;
    padding: 10px;
    gap: 14px;
    border: 1px solid var(--line);
    background-color: #2a1c24df;
    border-radius: 10px;
    text-align: left;
  }
  .channels button + button {
    margin-top: 10px;
  }
  .channels button[aria-pressed='true'] {
    border-color: #c493f5;
    background-color: #472955e6;
  }
  .channels button:hover {
    background-color: #3e283c;
  }
  .mini {
    width: 34%;
    aspect-ratio: 16/10;
    border-radius: 6px;
    flex: none;
  }
  .channel {
    min-width: 0;
  }
  .channel .title {
    font-size: 14px;
    font-weight: 600;
    color: #e6d8d7;
  }
  .count {
    font-size: 12px;
    color: var(--violet);
    text-transform: uppercase;
    gap: 5px;
    word-spacing: 4px;
    margin-top: 4px;
  }
</style>
