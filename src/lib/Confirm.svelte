<script lang="ts">
  import { onMount } from "svelte";
  import { CodeXml, Save, X } from "./icons";

  let {
    activation = false,
    accept,
    decline,
    dismiss
  }: {
    activation?: boolean;
    accept: () => void;
    decline: () => void;
    dismiss: () => void;
  } = $props();

  let dialog: HTMLDialogElement;
  onMount(() => dialog.showModal());
</script>

<dialog
  bind:this={dialog}
  class="confirm"
  aria-labelledby="confirm-title"
  aria-describedby="confirm-body"
  oncancel={(event) => {
    event.preventDefault();
    dismiss();
  }}
>
  <button class="icon" aria-label="Fermer la confirmation" onclick={dismiss}><X size={18} /></button>
  <div class="ornament-line">
    {#if activation}<CodeXml size={28} />{:else}<Save size={24} />{/if}
  </div>
  <h2 id="confirm-title">{activation ? "Mode développeur" : "Modifications non sauvegardées"}</h2>
  <p id="confirm-body">
    {#if activation}
      Ce mode est réservé aux développeurs et au diagnostic des problèmes techniques du jeu.
      <strong>Voulez-vous l’activer pour cette session ?</strong>
    {:else}
      Voulez-vous sauvegarder vos modifications avant de fermer les paramètres ?
    {/if}
  </p>
  <div class="choices">
    <button class="soft" onclick={decline}>{activation ? "Non" : "Annuler les modifications"}</button>
    <button class="gold" onclick={accept}>{activation ? "Oui" : "Sauvegarder"}</button>
  </div>
</dialog>

<style>
  dialog {
    width: min(460px, 88vw);
    padding: 26px 30px 28px;
    background: radial-gradient(ellipse at top, #4a2d22, transparent 65%), #241819;
    color: var(--cream);
    border: 1px solid #b07d47;
    border-radius: 14px;
    text-align: center;
    box-shadow: 0 20px 70px #100607bb;
  }
  dialog::backdrop {
    background: #10080bbf;
    backdrop-filter: blur(4px);
  }
  .icon {
    position: absolute;
    top: 6px;
    right: 6px;
  }
  .ornament-line,
  .choices {
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 14px;
  }
  .ornament-line {
    color: #ffca70;
  }
  .ornament-line::before,
  .ornament-line::after {
    content: "";
    width: 75px;
    height: 1px;
    background: linear-gradient(90deg, transparent, #dda557);
  }
  .ornament-line::after {
    transform: rotate(180deg);
  }
  h2 {
    font:
      700 18px Arena,
      serif;
    margin: 15px 0 12px;
  }
  p {
    color: #dec8b7;
    font-size: 15px;
    line-height: 1.5;
    margin: 0;
  }
  strong {
    display: block;
    margin-top: 9px;
    color: var(--cream);
  }
  .choices {
    margin-top: 24px;
  }
  .choices button {
    min-width: 120px;
    min-height: 41px;
  }
</style>
