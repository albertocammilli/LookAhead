/** L'icona dell'app con le righe che scorrono e rientrano dal lato opposto. Compare solo se
 *  l'attesa supera 0,3 s (il ritardo è nel CSS). */

const ROSSO = ["#f80d16", "#fb5052"];
const ARANCIO = ["#fb8802", "#fdab47"];

function pezzo(x: number, riga: number, colonna: number): string {
  const [bordo, dentro] = (riga + colonna) % 2 === 0 ? ROSSO : ARANCIO;
  const tondo = riga === 1 && colonna === 1;
  const y = riga * 28 + 1.5;
  return (
    `<rect x="${x + 1.5}" y="${y}" width="25" height="25" rx="${tondo ? 12.5 : 6}" fill="${bordo}"/>` +
    `<rect x="${x + 4.5}" y="${y + 3}" width="19" height="19" rx="${tondo ? 9.5 : 4}" fill="${dentro}"/>`
  );
}

export function attesa(classe = "attesa"): string {
  const righe = [0, 1, 2].map((r) => `<g>${[0, 1, 2, 3, 4, 5].map((c) => pezzo(c * 28, r, c % 3)).join("")}</g>`).join("");
  return `<svg class="${classe}" viewBox="0 0 84 84" aria-hidden="true">${righe}</svg>`;
}
