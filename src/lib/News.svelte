<script lang="ts">
  import { onMount } from "svelte";
  import {
    ArrowUpRight,
    ChevronRight,
    Frown,
    LoaderCircle,
    Megaphone,
    RotateCw,
    ScrollText
  } from "./icons";
  import { desktop, launcher, type Link } from "./launcher";
  import { coverSrc, headline, initialArticles, parseArticles, published } from "./news";
  import { remember } from "./preferences";
  import { everyTenMinutes } from "./refresh";

  let { open }: { open: (target: Link) => void } = $props();
  let articles = $state.raw(initialArticles());
  let loading = $state(false);
  let failed = $state(false);

  async function refresh() {
    if (loading) return;
    loading = true;
    try {
      articles = parseArticles(await launcher.articles());
      failed = false;
      remember("articles", JSON.stringify(articles));
    } catch {
      failed = true;
    } finally {
      loading = false;
    }
  }

  onMount(() => {
    if (!desktop) return;
    void refresh();
    return everyTenMinutes(refresh);
  });
</script>

<section class="feed" aria-label="Dernières actualités">
  {#each articles as article, i (article.slug)}
    <button class="story" class:feature={i === 0} onclick={() => open(`article:${article.slug}`)}>
      {#if i === 0}
        <img
          src={coverSrc(article)}
          alt=""
          draggable="false"
          referrerpolicy="no-referrer"
          onerror={(e) => {
            if (
              e.currentTarget instanceof HTMLImageElement &&
              !e.currentTarget.src.endsWith("/background.jpg")
            )
              e.currentTarget.src = "/background.jpg";
          }}
        />
      {/if}
      <span class="entry">
        {#if i === 0}<Megaphone />{:else}<ScrollText />{/if}
        <span class="copy">
          <span class="meta">
            {#if i === 0}À la une{/if}
            <time datetime={article.publishedAt}>{published(article)}</time>
          </span>
          <strong>{headline(article)}</strong>
        </span>
        <ChevronRight size={17} />
      </span>
    </button>
  {/each}
  {#if !articles.length && (loading || failed)}
    <div class="unavailable" role="status">
      {#if loading}
        <LoaderCircle class="spin" size={28} />
        Chargement des actualités…
      {:else}
        <Frown size={46} strokeWidth={1.6} />
        <strong>Actualités indisponibles</strong>
        <p>Impossible de se connecter au service d’actualités.</p>
        <button onclick={refresh}><RotateCw size={16} /> Réessayer</button>
      {/if}
    </div>
  {:else}
    <button class="archive" onclick={() => open("news")}>
      Toutes les actualités <ArrowUpRight size={16} />
    </button>
  {/if}
</section>

<style>
  .feed {
    position: absolute;
    top: 4%;
    bottom: 4%;
    right: var(--frame);
    width: var(--column);
    display: flex;
    flex-direction: column;
    justify-content: center;
    gap: clamp(7px, 1.4vh, 16px);
  }
  .story,
  .unavailable {
    background: linear-gradient(115deg, #312220f7, #1a1115f5);
    border: 1px solid #eec28a50;
    border-radius: 12px;
    box-shadow:
      0 6px 18px #12060955,
      inset 0 1px #fff3cc0a;
  }
  .story {
    flex-direction: column;
    flex: none;
    gap: 0;
    overflow: hidden;
    text-align: left;
  }
  .unavailable {
    display: grid;
    justify-items: center;
    gap: 10px;
    padding: clamp(20px, 4vh, 38px) 16px;
    text-align: center;
  }
  .unavailable :global(svg) {
    color: var(--gold);
  }
  .unavailable p {
    margin: 0;
    max-width: 26ch;
    font-size: 14px;
    color: #dec6b6;
  }
  .unavailable button {
    margin-top: 6px;
    padding: 8px 18px;
    border: 1px solid #bd874a;
    background: #e5a45011;
    border-radius: 7px;
    font-size: 14px;
  }
  .unavailable button:hover {
    border-color: var(--gold);
    background: #e5a45022;
  }
  .feature {
    flex-shrink: 1;
    min-height: 0;
    background: linear-gradient(110deg, #44281d, #201516);
    border-color: #e8ab57;
  }
  .story:hover {
    border-color: var(--gold);
    filter: brightness(1.13);
  }
  .feature img {
    display: block;
    object-fit: cover;
    width: 100%;
    min-height: 0;
    height: min(27vh, 18vw, 290px);
    mask-image: linear-gradient(black 88%, transparent);
  }
  .entry {
    display: flex;
    align-items: center;
    gap: clamp(10px, 1.15vw, 19px);
    width: 100%;
    flex: none;
    padding: clamp(9px, 1.55vh, 20px) 4%;
  }
  .archive {
    align-self: flex-end;
    flex: none;
    padding: 4px 0 4px 8px;
    gap: 5px;
    color: #f1ce9b;
    font-size: clamp(13px, 1.2vw, 16px);
    text-shadow: 0 1px 4px #16090b;
  }
  .archive:hover {
    color: var(--gold);
    text-decoration: underline;
    text-underline-offset: 3px;
  }
  .archive:only-child {
    margin-top: auto;
  }
  .entry :global(svg) {
    color: var(--gold);
  }
  .entry :global(svg:first-child) {
    width: clamp(18px, 1.9vw, 29px);
  }
  .copy {
    display: grid;
    flex: 1;
    min-width: 0;
    gap: 4px;
  }
  .meta {
    font-size: clamp(10px, 1vw, 13px);
    color: var(--gold);
    font-weight: 900;
    text-transform: uppercase;
    letter-spacing: 1.3px;
  }
  time {
    font-weight: 650;
    text-transform: none;
    color: #e1c5af;
    font-size: clamp(11px, 1vw, 14px);
    letter-spacing: 0;
    white-space: nowrap;
  }
  .feature time::before {
    content: "·";
    margin: 0 8px;
  }
  strong {
    display: -webkit-box;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    -webkit-box-orient: vertical;
    overflow: hidden;
    overflow-wrap: anywhere;
    line-height: 1.22;
    font-weight: 840;
    font-size: clamp(14px, min(1.35vw, 2.25vh), 21px);
  }
  .feature strong {
    font-size: clamp(15px, min(1.5vw, 2.5vh), 24px);
    line-height: 1.16;
    letter-spacing: -0.3px;
    text-wrap: balance;
  }
  @media (max-height: 650px) {
    .entry {
      padding-block: 6px;
    }
    time,
    .meta {
      font-size: 11px;
    }
    .copy {
      gap: 2px;
    }
  }
</style>
