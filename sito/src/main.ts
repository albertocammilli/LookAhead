import "./stile.css";
import { attesa } from "./attesa.ts";
import { paragone } from "./paragone.ts";
import type { CuboInScena } from "./cubo.ts";

const REPO = "albertocammilli/LookAhead";
const GITHUB = `https://github.com/${REPO}`;
const SCARICA = `${GITHUB}/releases/latest/download`;
/** Lo stesso scramble della schermata principale, che sbuca sotto il cubo. */
const SCRAMBLE = "D R2 F2 D U B2 R2 B' L D2 U' L2 R2 F2 L2 B' L F U";

const pagina = document.documentElement;
const calmo = matchMedia("(prefers-reduced-motion: reduce)").matches;
const tutti = <T extends HTMLElement>(s: string) => document.querySelectorAll<T>(s);
const uno = <T extends HTMLElement>(s: string) => document.querySelector<T>(s)!;
const due = (it: string, en: string) => (pagina.lang === "it" ? it : en);

/* ---------- pulsanti ---------- */

const STELLA = `<svg viewBox="0 0 24 24" fill="currentColor" aria-hidden="true"><path d="M12 2.6l2.9 5.9 6.5.95-4.7 4.58 1.1 6.47L12 17.45 6.2 20.5l1.1-6.47L2.6 9.45l6.5-.95z"/></svg>`;

function pulsante(classe: string, href: string, dentro: string, attributi = ""): string {
  return `<a class="pulsante ${classe}" href="${href}" ${attributi}><span>${dentro}</span><span class="pieno" aria-hidden="true">${dentro}</span></a>`;
}

const EXE = `${SCARICA}/LookAhead-Setup.exe`;
const APK = `${SCARICA}/LookAhead.apk`;
const AVVISO = {
  pc: due("Se Windows mostra un avviso: «Ulteriori informazioni», poi «Esegui comunque».", "If Windows shows a warning: “More info”, then “Run anyway”."),
  android: due(
    "Android chiederà il permesso di installare app dal browser: consentilo, poi apri il file.",
    "Android will ask for permission to install apps from the browser: allow it, then open the file.",
  ),
};

/* chi è su Android non scarica per sbaglio l'installatore di Windows: glielo dice un riquadro */
const suAndroid = /android/i.test(navigator.userAgent);
const riquadro = uno<HTMLDialogElement>("[data-android]");
riquadro.innerHTML = `
  <div class="foglio">
    <img src="/schermate/android.webp" width="540" height="1200" alt="${due("LookAhead su Android", "LookAhead on Android")}" />
    <div class="parole">
      <h2>${due("Questa è la versione per PC", "This is the PC version")}</h2>
      <p>${due("LookAhead c'è anche per Android: scaricala da qui.", "LookAhead is on Android too: get it here.")}</p>
    </div>
    <div class="scelte">
      ${pulsante("", APK, due("Scarica per Android", "Download for Android"), "data-apk")}
      <a class="altro" href="${EXE}" data-exe>${due("Scarica comunque quella per PC", "Download the PC version anyway")}</a>
      <p class="avviso">${AVVISO.android}</p>
    </div>
    <button type="button" class="chiudi">${due("Chiudi", "Close")}</button>
  </div>`;
riquadro.addEventListener("click", (e) => {
  const t = e.target as Element;
  if (t === riquadro || t.closest(".chiudi") || t.closest("[data-exe]")) riquadro.close();
  if (t.closest("[data-apk]")) riquadro.querySelector(".scelte")!.classList.add("avvisato");
});

for (const posto of tutti("[data-azioni]")) {
  posto.innerHTML = `
    <div class="coppia">
      ${pulsante("", EXE, due("Scarica", "Download"), "data-scarica")}
      ${pulsante("oro", GITHUB, STELLA + due("Star su GitHub", "Star on GitHub"))}
    </div>
    <p class="avviso">${AVVISO.pc}</p>`;
  posto.querySelector("[data-scarica]")!.addEventListener("click", (e) => {
    if (suAndroid) {
      e.preventDefault();
      riquadro.showModal();
    } else posto.classList.add("avvisato");
  });
}

/* ---------- schermate ---------- */

const SCHERMATE: [nome: string, it: string, en: string][] = [
  ["home", "Schermata principale", "Main screen"],
  ["corsa", "Solve in corso", "Solve running"],
  ["grafico", "Andamento della sessione", "Session trends"],
  ["andamento", "Progressi nel tempo", "Progress over time"],
  ["record", "Record", "Records"],
  ["profilo", "Profilo", "Profile"],
  ["casi", "Trainer, tutti i casi", "Trainer, every case"],
];
const grande = uno<HTMLDialogElement>("[data-grande]");
const grandeImg = grande.querySelector("img")!;

uno("[data-galleria]").ariaLabel = due("Schermate", "Screenshots");
uno("[data-galleria]").innerHTML = SCHERMATE.map(
  ([nome, it, en], i) => `
  <figure>
    <button type="button" class="quadro" data-nome="${nome}">
      ${attesa()}
      <img src="/schermate/${nome}-1920.webp" srcset="/schermate/${nome}-960.webp 960w, /schermate/${nome}-1920.webp 1920w"
        sizes="${i === 0 ? "min(100vw, 82rem)" : "(max-width: 40rem) 100vw, min(50vw, 40rem)"}"
        width="1920" height="991" alt="LookAhead Timer: ${due(it, en).toLowerCase()}" ${i > 2 ? 'loading="lazy"' : ""} decoding="async" />
    </button>
    <figcaption>${due(it, en)}</figcaption>
  </figure>`,
).join("");

for (const q of tutti<HTMLButtonElement>(".quadro")) {
  const img = q.querySelector("img")!;
  const pronta = () => q.classList.add("pronto");
  if (img.complete && img.naturalWidth) pronta();
  else img.addEventListener("load", pronta, { once: true });
  q.addEventListener("click", () => {
    // finché sbuca soltanto, toccarla porta giù
    if (inCima()) {
      scrollTo({ top: 160, behavior: calmo ? "auto" : "smooth" });
      return;
    }
    grandeImg.src = `/schermate/${q.dataset.nome}-1920.webp`;
    grandeImg.alt = img.alt;
    grande.showModal();
  });
}
grande.addEventListener("click", () => grande.close());

paragone(uno("[data-paragone]"), calmo, due);

/* ---------- logo in chiusura: le righe scorrono una volta quando ci si arriva ---------- */

const logo = uno("[data-logo]");
logo.innerHTML = attesa("icona");
const vistoLogo = new IntersectionObserver(
  ([v]) => {
    if (!v.isIntersecting) return;
    vistoLogo.disconnect();
    logo.classList.add("gira");
  },
  { threshold: 1 },
);
vistoLogo.observe(logo);

/* ---------- lingua: ogni lingua è una pagina, qui si ricorda solo la scelta ---------- */

uno("[data-lingua]").addEventListener("click", (e) => {
  try {
    localStorage.setItem("lingua", (e.currentTarget as HTMLElement).dataset.lingua!);
  } catch {
    /* senza memoria decide la lingua del browser */
  }
});

/* ---------- cima della pagina: il cubo c'è solo lì ---------- */

let cubo: CuboInScena | undefined;
const inCima = () => scrollY <= 4;
/** In cima la prima schermata sbuca dal fondo: fa capire che sotto c'è altro. */
function sbuca(): void {
  const sotto = uno(".galleria").offsetTop; // dentro la pila, che in cima parte da zero
  pagina.style.setProperty("--giu-schermate", `calc(100svh - var(--sbuca) - ${sotto}px)`);
}
new ResizeObserver(sbuca).observe(uno(".testata"));
sbuca();
function aggiorna(): void {
  const stato = inCima() ? "si" : "no";
  if (pagina.dataset.cima === stato) return;
  pagina.dataset.cima = stato;
  cubo?.mostra(stato === "si");
}
addEventListener("scroll", aggiorna, { passive: true });

const ospite = uno(".cubo");
ospite.innerHTML = attesa();
import("./cubo.ts")
  .then(({ monta }) => {
    cubo = monta(ospite, SCRAMBLE, inCima(), calmo);
  })
  .catch(() => {
    // niente WebGL: lo stesso cubo, fermo
    ospite.insertAdjacentHTML("beforeend", `<img src="/cubo.webp" alt="" />`);
  })
  .finally(() => ospite.querySelector(".attesa")?.remove());
