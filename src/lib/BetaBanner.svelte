<script lang="ts"></script>

<div class="beta-banner">
  <svg aria-hidden="true" viewBox="0 0 200 56" fill="none">
    <defs>
      <linearGradient id="beta-gold">
        <stop stop-color="#aa692e" />
        <stop offset=".18" stop-color="#ffce72" />
        <stop offset=".5" stop-color="#fff0b0" />
        <stop offset=".82" stop-color="#ffce72" />
        <stop offset="1" stop-color="#aa692e" />
      </linearGradient>
      <linearGradient id="beta-fabric" x2="0" y2="1">
        <stop stop-color="#761e27" />
        <stop offset=".42" stop-color="#b43736" />
        <stop offset="1" stop-color="#67111e" />
      </linearGradient>
    </defs>
    <path d="M8 -2H192L175 37 110 47 100 55 90 47 25 37Z" fill="url(#beta-gold)" />
    <path d="M11 -2H189L173 35 109 45 100 52 91 45 27 35Z" fill="url(#beta-fabric)" />
    <path d="M16 -2 30 32 92 42 100 48 108 42 170 32 184 -2" stroke="#ffca72" opacity=".54" />
    <path d="M33 21 43 17 51 21 43 25ZM167 21 157 17 149 21 157 25Z" fill="url(#beta-gold)" />
  </svg>
  <span>BETA</span>
</div>

<style>
  .beta-banner {
    position: fixed;
    z-index: 11;
    top: 0;
    left: 50%;
    transform: translateX(-50%);
    font:
      700 clamp(16px, min(2vw, 2.8vh), 24px) Arena,
      serif;
    width: 10em;
    pointer-events: none;
    user-select: none;
    filter: drop-shadow(0 3px 4px #10060799);
  }
  svg {
    display: block;
    width: 100%;
  }
  span {
    position: absolute;
    inset: 0 0 24%;
    display: grid;
    place-items: center;
    color: #fff1c1;
    letter-spacing: 0.13em;
    padding-left: 0.13em;
    text-shadow: 0 2px 2px #450710;
  }
</style>
