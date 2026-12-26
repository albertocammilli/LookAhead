/** Chiaro e scuro a confronto: la barra segue il dito 1:1, dal punto in cui è stata presa. */

export function paragone(el: HTMLElement, calmo: boolean, due: (it: string, en: string) => string): void {
  el.innerHTML = `
    <img src="/schermate/scuro-1920.webp" width="1920" height="991" alt="${due("Tema scuro", "Dark theme")}" loading="lazy" draggable="false" />
    <img class="sopra" src="/schermate/chiaro-1920.webp" width="1920" height="991" alt="${due("Tema chiaro", "Light theme")}" loading="lazy" draggable="false" />
    <div class="barra"><div class="maniglia" tabindex="0" role="slider" aria-label="${due("Scuro / Chiaro", "Dark / Light")}" aria-valuemin="0" aria-valuemax="100">
      <svg viewBox="0 0 20 20" fill="none" stroke="currentColor" stroke-width="1.75" aria-hidden="true"><path d="M7 5l-5 5 5 5M13 5l5 5-5 5"/></svg>
    </div></div>`;
  const maniglia = el.querySelector<HTMLElement>(".maniglia")!;

  let x = 50;
  function metti(v: number): void {
    x = Math.min(100, Math.max(0, v));
    el.style.setProperty("--x", `${x}%`);
    maniglia.setAttribute("aria-valuenow", String(Math.round(x)));
  }

  // scivola fino a un punto partendo da dov'è adesso; un gesto nuovo lo interrompe subito
  let volo = 0;
  function scivola(meta: number, durata: number): void {
    cancelAnimationFrame(volo);
    if (calmo) return metti(meta);
    const da = x;
    const inizio = performance.now();
    const passo = (ora: number) => {
      const t = Math.min(1, Math.max(0, (ora - inizio) / durata));
      metti(da + (meta - da) * (1 - (1 - t) ** 4));
      if (t < 1) volo = requestAnimationFrame(passo);
    };
    volo = requestAnimationFrame(passo);
  }

  let scarto = 0;
  el.addEventListener("pointerdown", (e) => {
    if (e.button !== 0) return;
    cancelAnimationFrame(volo);
    el.setPointerCapture(e.pointerId);
    const r = el.getBoundingClientRect();
    const punto = ((e.clientX - r.left) / r.width) * 100;
    // presa vicino alla barra: si rispetta il punto di presa; lontano, la barra raggiunge il dito
    const vicino = Math.abs(punto - x) * r.width < 32 * 100;
    scarto = vicino ? x - punto : 0;
    if (!vicino) scivola(punto, 220);
    el.classList.add("preso");
    maniglia.focus({ preventScroll: true });
  });
  el.addEventListener("pointermove", (e) => {
    if (!el.hasPointerCapture(e.pointerId)) return;
    const r = el.getBoundingClientRect();
    cancelAnimationFrame(volo);
    metti(((e.clientX - r.left) / r.width) * 100 + scarto);
  });
  const lascia = () => el.classList.remove("preso");
  el.addEventListener("pointerup", lascia);
  el.addEventListener("pointercancel", lascia);

  maniglia.addEventListener("keydown", (e) => {
    const passo = e.shiftKey ? 10 : 2;
    const mosse: Record<string, number> = { ArrowLeft: x - passo, ArrowDown: x - passo, ArrowRight: x + passo, ArrowUp: x + passo, Home: 0, End: 100 };
    if (!(e.key in mosse)) return;
    e.preventDefault();
    cancelAnimationFrame(volo);
    metti(mosse[e.key]);
  });

  // la prima volta che si vede, la barra si sposta da sola: fa capire che si trascina
  metti(calmo ? 50 : 86);
  if (calmo) return;
  const occhio = new IntersectionObserver(
    ([v]) => {
      if (!v.isIntersecting) return;
      occhio.disconnect();
      if (x === 86) scivola(50, 1100);
    },
    { threshold: 0.55 },
  );
  occhio.observe(el);
}
