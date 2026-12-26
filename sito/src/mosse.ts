/** Un cubo 3x3 mescolato davvero: ogni adesivo ha una posizione, una faccia e un colore. */

export type Vettore = readonly [number, number, number];
export type Colore = "U" | "D" | "F" | "B" | "R" | "L";
export interface Adesivo {
  pos: Vettore;
  faccia: Vettore;
  colore: Colore;
}

// x = destra, y = alto, z = davanti
const FACCE: Record<Colore, Vettore> = {
  U: [0, 1, 0],
  D: [0, -1, 0],
  F: [0, 0, 1],
  B: [0, 0, -1],
  R: [1, 0, 0],
  L: [-1, 0, 0],
};

/** Un quarto di giro positivo attorno a un asse. */
function quarto([x, y, z]: Vettore, asse: number): Vettore {
  if (asse === 0) return [x, -z, y];
  if (asse === 1) return [z, y, -x];
  return [-y, x, z];
}

export function risolto(): Adesivo[] {
  const adesivi: Adesivo[] = [];
  for (const colore of Object.keys(FACCE) as Colore[]) {
    const faccia = FACCE[colore];
    for (let a = -1; a <= 1; a++) {
      for (let b = -1; b <= 1; b++) {
        const liberi = [a, b];
        const pos = faccia.map((v) => (v !== 0 ? v : liberi.shift()!)) as unknown as Vettore;
        adesivi.push({ pos, faccia, colore });
      }
    }
  }
  return adesivi;
}

export function mescola(scramble: string): Adesivo[] {
  let adesivi = risolto();
  for (const mossa of scramble.trim().split(/\s+/)) {
    const faccia = FACCE[mossa[0] as Colore];
    if (!faccia) throw new Error(`mossa sconosciuta: ${mossa}`);
    const asse = faccia.findIndex((v) => v !== 0);
    const segno = faccia[asse];
    // in senso orario guardando la faccia = quarto negativo attorno al suo asse
    const orari = mossa.endsWith("2") ? 2 : mossa.endsWith("'") ? 3 : 1;
    const quarti = segno > 0 ? (4 - orari) % 4 : orari;
    adesivi = adesivi.map((s) => {
      if (s.pos[asse] !== segno) return s;
      let { pos, faccia: f } = s;
      for (let i = 0; i < quarti; i++) {
        pos = quarto(pos, asse);
        f = quarto(f, asse);
      }
      return { pos, faccia: f, colore: s.colore };
    });
  }
  return adesivi;
}
