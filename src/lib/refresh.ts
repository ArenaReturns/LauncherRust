// WebViews can suspend timers while minimized. Catch up once on return.
export function everyTenMinutes(refresh: () => void) {
  const interval = 10 * 60_000;
  let due = Date.now() + interval;
  let timer = setTimeout(poll, interval);

  function poll() {
    clearTimeout(timer);
    due = Date.now() + interval;
    timer = setTimeout(poll, interval);
    refresh();
  }

  function resume() {
    if (!document.hidden && Date.now() >= due) poll();
  }

  document.addEventListener('visibilitychange', resume);
  return () => {
    clearTimeout(timer);
    document.removeEventListener('visibilitychange', resume);
  };
}
