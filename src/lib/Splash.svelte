<script lang="ts">
  import { Minus, X } from "./icons";
  import { bytes, windowControls, type SplashState } from "./launcher";

  let { state, version }: { state: SplashState; version: string } = $props();

  const message = $derived.by(() => {
    switch (state.phase) {
      case "checking":
        return "Vérification des mises à jour du launcher…";
      case "downloading":
        return `Téléchargement du launcher ${state.version}`;
      case "verifying":
        return "Vérification de la signature…";
      case "installing":
        return "Installation et redémarrage du launcher…";
      case "game":
        return "Vérification de la version du jeu…";
    }
  });
  const percent = $derived(
    state.phase === "downloading" && state.total
      ? Math.min(100, Math.floor((100 * state.received) / state.total))
      : null
  );
</script>

<section class="splash" data-tauri-drag-region aria-label="Démarrage du launcher">
  <div class="buttons">
    <button class="icon" aria-label="Réduire" onclick={() => windowControls?.minimize()}>
      <Minus size={19} />
    </button>
    <button
      class="icon quit"
      aria-label="Fermer"
      disabled={state.phase === "installing"}
      onclick={() => windowControls?.close()}
    >
      <X size={20} />
    </button>
  </div>
  <div class="center">
    <img src="/logo.webp" draggable="false" alt="Arena Returns" />
    <div class="meter" class:waiting={percent === null}>
      <div class="track"><span style:width={percent === null ? "32%" : percent + "%"}></span></div>
    </div>
    <div role="status">{message}</div>
    {#if state.phase === "downloading"}
      <small>
        {bytes(state.received)}{#if state.total}{` / ${bytes(state.total)} · ${percent} %`}{/if}
      </small>
    {/if}
  </div>
  <span class="version-label">Launcher {version}</span>
</section>

<style>
  .splash {
    z-index: 10;
    isolation: isolate;
    user-select: none;
  }
  .buttons {
    display: flex;
    position: absolute;
    top: 12px;
    right: 14px;
  }
  .center {
    text-align: center;
    pointer-events: none;
    width: clamp(340px, 38vw, 560px);
    height: calc(var(--logo-height) + var(--status-height));
    font-size: clamp(16px, 1.5vw, 21px);
    font-weight: 750;
    text-shadow: 0 2px 6px #160907;
  }
  .meter {
    position: relative;
    margin: 32px 12px 24px;
  }
  .meter::before,
  .meter::after {
    content: "";
    position: absolute;
    width: 7px;
    height: 7px;
    top: 50%;
    transform: translateY(-50%) rotate(45deg);
    background: var(--gold);
    box-shadow:
      0 0 0 2px #32170e,
      0 0 0 3px #efa445;
  }
  .meter::before {
    left: -10px;
  }
  .meter::after {
    right: -10px;
  }
  .track {
    height: 6px;
    border-block: 1px solid #e8a14787;
    background: #210f0e;
    overflow: hidden;
  }
  .track span {
    display: block;
    height: 100%;
    background: linear-gradient(90deg, #dd731f, #ffdb78);
    box-shadow: 0 0 12px #ec9026;
    transition: width 0.1s linear;
  }
  .waiting span {
    margin: auto;
    background: linear-gradient(90deg, transparent, #ffcc60, transparent);
    box-shadow: none;
  }
  @media (prefers-reduced-motion: no-preference) {
    .waiting span {
      animation: sweep 1.6s ease-in-out infinite alternate;
    }
  }
  @keyframes sweep {
    from {
      transform: translateX(-115%);
    }
    to {
      transform: translateX(115%);
    }
  }
  small {
    display: block;
    margin-top: 6px;
    color: var(--gold);
    font-variant-numeric: tabular-nums;
  }
  .version-label {
    position: absolute;
    bottom: 24px;
    font-size: 13px;
    color: #dec6b6;
    pointer-events: none;
  }
</style>
