/**
 * Da un solo `index.html` escono due pagine: `/` in inglese e `/it/` in italiano. Google vuole un
 * indirizzo per lingua. Nel sorgente i testi stanno in coppia, `class="it"` e `class="en"`: in ogni
 * pagina resta solo la sua lingua. Qui ci sono anche titolo, descrizione e dati per i motori.
 */
import type { Plugin } from "vite";

type Lingua = "it" | "en";

/** Se cambia, va cambiato anche in `public/robots.txt`. */
const SITO = "https://lookahead-timer.pages.dev";
const INDIRIZZO: Record<Lingua, string> = { en: `${SITO}/`, it: `${SITO}/it/` };
const SCARICA = "https://github.com/albertocammilli/LookAhead/releases/latest/download";

const TESTI: Record<Lingua, { titolo: string; descrizione: string; breve: string; anteprima: string; locale: string }> = {
  en: {
    titolo: "LookAhead Timer: free speedcubing timer for Windows and Android",
    descrizione:
      "Free, open source Rubik's Cube timer for Windows and Android, with statistics and personal records. On PC also an algorithm trainer, competition mode and Stackmat.",
    breve: "A free speedcubing timer for Windows and Android.",
    anteprima: `${SITO}/anteprima-en.jpg`,
    locale: "en_US",
  },
  it: {
    titolo: "LookAhead Timer: timer per speedcubing gratis per Windows e Android",
    descrizione:
      "Timer gratis e open source per il cubo di Rubik, per Windows e Android, con statistiche e record. Su PC anche trainer degli algoritmi, modalità gara e Stackmat.",
    breve: "Un timer per speedcubing gratis, per Windows e Android.",
    anteprima: `${SITO}/anteprima.jpg`,
    locale: "it_IT",
  },
};

function dati(l: Lingua): string {
  const t = TESTI[l];
  return JSON.stringify({
    "@context": "https://schema.org",
    "@graph": [
      // il nome sopra il risultato: senza, Google scrive quello del dominio (Cloudflare)
      { "@type": "WebSite", name: "LookAhead Timer", alternateName: ["LookAhead", new URL(SITO).host], url: INDIRIZZO.en },
      { "@type": "WebPage", url: INDIRIZZO[l], name: t.titolo, inLanguage: l, primaryImageOfPage: `${SITO}/schermate/home-1920.webp` },
      {
        "@type": "SoftwareApplication",
        name: "LookAhead Timer",
        alternateName: "LookAhead",
        description: t.descrizione,
        url: INDIRIZZO[l],
        image: t.anteprima,
        screenshot: `${SITO}/schermate/home-1920.webp`,
        applicationCategory: "UtilitiesApplication",
        operatingSystem: "Windows 10, Windows 11, Android",
        downloadUrl: [`${SCARICA}/LookAhead-Setup.exe`, `${SCARICA}/LookAhead.apk`],
        license: "https://opensource.org/license/mit",
        offers: { "@type": "Offer", price: 0, priceCurrency: "EUR" },
      },
    ],
  });
}

function testa(l: Lingua): string {
  const t = TESTI[l];
  return `<title>${t.titolo}</title>
    <meta name="description" content="${t.descrizione}" />
    <meta name="robots" content="max-image-preview:large" />
    <link rel="canonical" href="${INDIRIZZO[l]}" />
    <link rel="alternate" hreflang="en" href="${INDIRIZZO.en}" />
    <link rel="alternate" hreflang="it" href="${INDIRIZZO.it}" />
    <link rel="alternate" hreflang="x-default" href="${INDIRIZZO.en}" />
    <meta property="og:type" content="website" />
    <meta property="og:site_name" content="LookAhead Timer" />
    <meta property="og:title" content="LookAhead Timer" />
    <meta property="og:description" content="${t.breve}" />
    <meta property="og:url" content="${INDIRIZZO[l]}" />
    <meta property="og:locale" content="${t.locale}" />
    <meta property="og:image" content="${t.anteprima}" />
    <meta property="og:image:width" content="1200" />
    <meta property="og:image:height" content="630" />
    <script type="application/ld+json">${dati(l)}</script>`;
}

function pagina(html: string, l: Lingua): string {
  const altra = l === "it" ? "en" : "it";
  return html
    .replace(new RegExp(`\\s*<(span|a) class="${altra}"[^>]*>[^]*?</\\1>`, "g"), "")
    .replace(/<html lang="[^"]*"/, `<html lang="${l}"`)
    .replace("<!--testa-->", () => testa(l));
}

function mappa(): string {
  const altre = (["en", "it"] as const).map((l) => `    <xhtml:link rel="alternate" hreflang="${l}" href="${INDIRIZZO[l]}"/>`);
  altre.push(`    <xhtml:link rel="alternate" hreflang="x-default" href="${INDIRIZZO.en}"/>`);
  const voci = (["en", "it"] as const).map((l) => `  <url>\n    <loc>${INDIRIZZO[l]}</loc>\n${altre.join("\n")}\n  </url>`);
  return `<?xml version="1.0" encoding="UTF-8"?>
<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9" xmlns:xhtml="http://www.w3.org/1999/xhtml">
${voci.join("\n")}
</urlset>
`;
}

export function pagine(): Plugin {
  let compila = false;
  return {
    name: "lookahead-pagine",
    enforce: "post",
    configResolved(c) {
      compila = c.command === "build";
    },
    // in locale: l'indirizzo decide la lingua
    transformIndexHtml(html, ctx) {
      return compila ? html : pagina(html, /^\/it(\/|$)/.test(ctx.originalUrl ?? "") ? "it" : "en");
    },
    generateBundle(_, pezzi) {
      const indice = pezzi["index.html"];
      if (indice?.type !== "asset") throw new Error("manca index.html");
      const html = String(indice.source);
      if (!html.includes("<!--testa-->")) throw new Error("in index.html manca <!--testa-->");
      indice.source = pagina(html, "en");
      this.emitFile({ type: "asset", fileName: "it/index.html", source: pagina(html, "it") });
      this.emitFile({ type: "asset", fileName: "sitemap.xml", source: mappa() });
    },
  };
}
