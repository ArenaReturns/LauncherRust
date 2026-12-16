<script lang="ts">
  import { CodeXml, Gamepad2, ShieldAlert } from './icons';
  import { onMount } from 'svelte';
  import { launcher, type GameArguments, type Settings } from './launcher';

  let { draft = $bindable() }: { draft: Settings } = $props();
  let fields = $state<GameArguments | null>();
  let filter = $state('');
  const visible = $derived(
    fields?.options.filter(({ key, description }) =>
      (key + ' ' + description).toLowerCase().includes(filter.trim().toLowerCase())
    ) ?? []
  );
  onMount(() => {
    void launcher.gameArguments(draft.devGameArgs).then(
      (result) => (fields = result),
      () => (fields = null)
    );
  });

  function update() {
    if (!fields) return;
    const tokens = [];
    for (const { key, type, value } of fields.options) {
      if (!value) continue;
      if (type === 'boolean' && value === 'true') tokens.push(key);
      else {
        const quoted = /[\s"'\\]/.test(value) ? JSON.stringify(value) : value;
        tokens.push(key + '=' + quoted);
      }
    }
    draft.devGameArgs = [...tokens, fields.custom.trim()].filter(Boolean).join(' ');
  }
</script>

<div class="columns">
  <section>
    <h3><CodeXml />Lancement</h3>
    <div class="target">
      <fieldset>
        <legend>Canal CDN</legend>
        <div class="channels">
          {#each ['production', 'staging'] as channel}
            <label>
              <input
                type="radio"
                name="cdn"
                value={channel}
                bind:group={draft.devCdnEnvironment}
              />
              <span>{channel === 'production' ? 'Production' : 'Staging'}</span>
            </label>
          {/each}
        </div>
      </fieldset>
      <label>
        Version forcée
        <input
          type="text"
          spellcheck="false"
          maxlength="96"
          placeholder="Automatique"
          bind:value={draft.devForceVersion}
        />
      </label>
    </div>
    <label>
      Arguments Java supplémentaires
      <textarea
        rows="2"
        spellcheck="false"
        placeholder="-Ddebug=true"
        bind:value={draft.devExtraJavaArgs}
      ></textarea>
    </label>
    {#if fields}
      <label>
        Autres arguments du jeu
        <textarea
          rows="2"
          spellcheck="false"
          placeholder="CLE=valeur"
          value={fields.custom}
          oninput={(event) => {
            if (fields) fields.custom = event.currentTarget.value;
            update();
          }}
        ></textarea>
      </label>
    {/if}
    <p class="warning">
      <ShieldAlert size={18} />Les arguments Java peuvent exécuter du code. Utilise uniquement des
      options de confiance.
    </p>
  </section>
  <section>
    <h3>
      <Gamepad2 />Options du jeu {#if fields}<small>{fields.options.length}</small>{/if}
    </h3>
    {#if fields === undefined}
      <p>Chargement des options…</p>
    {:else if fields}
      <input
        type="search"
        aria-label="Rechercher une option"
        placeholder="Rechercher une option…"
        spellcheck="false"
        bind:value={filter}
      />
      <div class="options">
        {#each visible as field (field.key)}
          <label class="field">
            <span>{field.key}</span>
            {#if field.type === 'boolean'}
              <input
                type="checkbox"
                role="switch"
                aria-label={field.key}
                checked={field.value === 'true'}
                onchange={(event) => {
                  field.value = event.currentTarget.checked ? 'true' : null;
                  update();
                }}
              />
            {/if}
            <small>{field.description}</small>
            {#if field.type !== 'boolean'}
              <input
                type={field.type === 'number' ? 'number' : 'text'}
                aria-label={field.key}
                step={field.type === 'number' ? 'any' : undefined}
                spellcheck="false"
                value={field.value ?? ''}
                oninput={(event) => {
                  field.value = event.currentTarget.value;
                  update();
                }}
              />
            {/if}
          </label>
        {:else}
          <p>Aucune option trouvée.</p>
        {/each}
      </div>
    {:else}
      <p>
        Les options du client ne sont pas disponibles sous forme de liste. Tu peux saisir les arguments
        directement.
      </p>
      <label>
        Arguments du jeu
        <textarea
          rows="6"
          spellcheck="false"
          placeholder="DEV_MODE PROFIL=Test"
          bind:value={draft.devGameArgs}
        ></textarea>
      </label>
    {/if}
  </section>
</div>

<style>
  .columns {
    display: grid;
    grid-template-columns: minmax(0, 0.85fr) minmax(0, 1.15fr);
    gap: var(--edge);
    min-height: 0;
  }
  section {
    display: flex;
    flex-direction: column;
    gap: clamp(13px, 2.5vh, 23px);
    min-height: 0;
    overflow: auto;
    scrollbar-width: thin;
    scrollbar-color: #92643a transparent;
  }
  section + section {
    border-left: 1px solid var(--line);
    padding-left: var(--edge);
  }
  .target {
    display: grid;
    grid-template-columns: minmax(170px, 1.55fr) minmax(0, 1fr);
    gap: 12px;
  }
  section > label,
  .target > label,
  fieldset {
    display: grid;
    gap: 6px;
    font-size: 14px;
    font-weight: 750;
  }
  fieldset,
  legend {
    min-width: 0;
    margin: 0;
    padding: 0;
    border: 0;
  }
  legend {
    margin-bottom: 6px;
  }
  .channels {
    display: grid;
    grid-template-columns: 1.2fr 1fr;
    padding: 3px;
    gap: 3px;
    border-radius: 8px;
    background: #180f11b8;
    border: 1px solid #79543c;
  }
  .channels label {
    position: relative;
    display: grid;
    cursor: pointer;
  }
  .channels input {
    position: absolute;
    opacity: 0;
    inset: 0;
    margin: 0;
    cursor: pointer;
  }
  .channels span {
    display: grid;
    place-items: center;
    border-radius: 5px;
    color: var(--muted);
    font-size: 13px;
    font-weight: 800;
  }
  .channels label:hover span {
    background: #ffce7414;
    color: var(--cream);
  }
  .channels input:checked + span {
    background: linear-gradient(#694125, #452619);
    box-shadow: inset 0 0 0 1px #e6a14e;
    color: var(--gold);
    text-shadow: 0 1px 2px #190e0c;
  }
  .channels input:focus-visible + span {
    text-decoration: underline;
    text-underline-offset: 3px;
  }
  input:not([type='radio']),
  textarea {
    color: var(--cream);
    background-color: #180f11b8;
    border: 1px solid #79543c;
    border-radius: 7px;
    padding: 9px 11px;
    font:
      14px/1.35 'Nunito Sans Variable',
      sans-serif;
    min-width: 0;
    width: 100%;
    outline: none;
  }
  input:focus,
  textarea:focus {
    border-color: #ffbf64;
  }
  textarea {
    resize: none;
  }
  input::placeholder,
  textarea::placeholder {
    color: #aa948a;
  }
  section .warning {
    display: flex;
    gap: 9px;
    margin: 0;
    font-size: 13px;
    color: #e8c697;
  }
  section:first-child {
    justify-content: space-between;
  }
  .warning :global(svg) {
    flex: none;
  }
  h3 small {
    font-size: 13px;
    color: var(--gold);
    margin-left: auto;
  }
  .options {
    overflow: auto;
    flex: 1;
    min-height: 125px;
    scrollbar-width: thin;
    scrollbar-color: #996f4c transparent;
    border-block: 1px solid var(--line);
  }
  .field {
    display: grid;
    grid-template-columns: minmax(0, 1fr) auto;
    gap: 5px 12px;
    padding: 13px 10px 13px 0;
    align-items: center;
    overflow-wrap: anywhere;
  }
  .field + .field {
    border-top: 1px solid #ffdc9b19;
  }
  .field span {
    font-size: 13px;
    font-weight: 850;
    color: #ffda92;
    user-select: text;
  }
  .field small {
    color: var(--muted);
    line-height: 1.4;
    font-size: 13px;
  }
  .field small,
  .field input:not([type='checkbox']) {
    grid-column: 1 / -1;
  }
  input[type='checkbox'] {
    appearance: none;
    cursor: pointer;
    width: 36px;
    height: 20px;
    padding: 3px;
    background: #4a3838;
    border-radius: 12px;
    border-color: #7f6254;
  }
  input[type='checkbox']::before {
    display: block;
    content: '';
    background: #dbc6bc;
    width: 12px;
    height: 12px;
    border-radius: 50%;
  }
  input[type='checkbox']:checked {
    background: #ffb449;
    border-color: #ffd888;
  }
  input[type='checkbox']:checked::before {
    transform: translateX(16px);
    background: #462213;
  }
  input[type='checkbox']:focus-visible {
    box-shadow: inset 0 0 0 2px var(--cream);
  }
  @media (max-height: 675px) {
    section {
      gap: 8px;
    }
    textarea {
      height: 51px;
    }
    input:not([type='radio']),
    textarea {
      padding: 6px 9px;
    }
    section > label {
      gap: 3px;
    }
  }
</style>
