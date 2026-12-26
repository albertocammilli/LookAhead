import { BufferAttribute, BufferGeometry, Color, Vector3 } from "three";
import type { Adesivo } from "./mosse.ts";

/* I pezzi di uno speedcube senza adesivi, costruiti faccia per faccia. Le proporzioni sono quelle
 * dei cubi da gara: facce piatte, spigoli esterni appena arrotondati, fessure sottili e, dove si
 * incontrano quattro pezzi, angoli tondi (molto sui centri, meno sugli spigoli, poco sugli angoli)
 * che lasciano una piccola apertura a stella. */

/** Mezzo lato di un pezzo: il resto fino a 0,5 è metà fessura. */
const MEZZO = 0.4935;
/** Raccordo tra la faccia e i suoi fianchi, dentro le fessure. */
const RACCORDO = 0.018;
/** Raccordo tra due facce colorate: lo spigolo del cubo. */
const SPIGOLO = 0.07;
/** Quanto scendono i fianchi dentro la fessura. */
export const FONDO = 0.24;
/** Raggio dell'angolo interno secondo quante facce colorate ha il pezzo: centro, spigolo, angolo. */
const ANGOLO = [0, 0.42, 0.23, 0.1];
const PASSI_ARCO = 14;
/** Quanto la lacca si incurva verso il bordo e quanto ogni pezzo è storto (radianti): le facce
 *  restano piatte, ma i riflessi cambiano da un pezzo all'altro come su un cubo vero. */
const CURVA = 0.02;
const STORTO = 0.012;

/** Anelli dalla faccia verso l'interno: `giro` da 0 a 1 lungo il raccordo, poi `z` di profondità.
 *  `luce` = quanto resta del colore. */
const ANELLI: { giro: number; z?: number; luce: number }[] = [
  { giro: 0, luce: 1 },
  { giro: 0.2, luce: 1 },
  { giro: 0.4, luce: 1 },
  { giro: 0.6, luce: 1 },
  { giro: 0.8, luce: 0.95 },
  { giro: 1, luce: 0.85 },
  { giro: 1, z: RACCORDO + 0.03, luce: 0.42 },
  { giro: 1, z: FONDO, luce: 0.06 },
];

/** Un punto del contorno: posto (u, v), profondità sotto la faccia e normale (u, v, faccia). */
interface Punto {
  u: number;
  v: number;
  z: number;
  n: [number, number, number];
  /** Sullo spigolo del cubo: il colore non si scurisce scendendo. */
  pieno?: boolean;
  /** Da 0 a 1: quanto il punto è nell'ombra della fessura. */
  buio?: number;
}

/** Come scende un lato: quanto rientra, a che profondità, e la normale (verso fuori, verso l'alto). */
function profilo(esterno: boolean, giro: number, z?: number): { rientro: number; z: number; fuori: number; alto: number } {
  if (esterno) {
    // due facce colorate si dividono lo spigolo a metà (45°): nessuna riga in mezzo
    const alto = 1 / Math.hypot(1, giro);
    const fuori = giro * alto;
    if (z !== undefined) return { rientro: z, z, fuori, alto };
    return { rientro: SPIGOLO * (1 - fuori), z: SPIGOLO * (1 - alto), fuori, alto };
  }
  if (z !== undefined) return { rientro: 0, z, fuori: 1, alto: 0 };
  const t = (giro * Math.PI) / 2;
  return { rientro: RACCORDO * (1 - Math.sin(t)), z: RACCORDO * (1 - Math.cos(t)), fuori: Math.sin(t), alto: Math.cos(t) };
}

/** Il contorno di una faccia a un certo anello. Lati: +u, +v, -u, -v; `esterni` = confinano con
 *  un'altra faccia colorata dello stesso pezzo. */
function contorno(esterni: boolean[], raggio: number, giro: number, z?: number): Punto[] {
  const lati = esterni.map((e) => profilo(e, giro, z));
  const punti: Punto[] = [];
  // i quattro angoli in senso antiorario, da (+u, +v)
  for (let q = 0; q < 4; q++) {
    const a = q;
    const b = (q + 1) % 4;
    const su = q === 0 || q === 3 ? 1 : -1;
    const sv = q < 2 ? 1 : -1;
    const [lu, lv] = q % 2 === 0 ? [lati[a], lati[b]] : [lati[b], lati[a]];
    const u = su * (MEZZO - lu.rientro);
    const v = sv * (MEZZO - lv.rientro);
    for (let i = 0; i <= PASSI_ARCO; i++) {
      const f = i / PASSI_ARCO;
      if (esterni[a] && esterni[b]) {
        // vertice del cubo: un ottavo di sfera diviso tra le tre facce
        const da = Math.min(1, 2 - 2 * f);
        const db = Math.min(1, 2 * f);
        const [du, dv] = q % 2 === 0 ? [da, db] : [db, da];
        const l = 1 / Math.hypot(1, giro * du, giro * dv);
        const n: Punto["n"] = [su * giro * du * l, sv * giro * dv * l, l];
        const r = SPIGOLO - (z ?? 0);
        punti.push({ u: su * (MEZZO - SPIGOLO) + r * n[0], v: sv * (MEZZO - SPIGOLO) + r * n[1], z: SPIGOLO - r * l, n, pieno: true });
      } else if (!esterni[a] && !esterni[b]) {
        const r = raggio - lu.rientro;
        const t = ((q + f) * Math.PI) / 2;
        const cu = Math.cos(t);
        const cv = Math.sin(t);
        punti.push({ u: u - su * r + cu * r, v: v - sv * r + cv * r, z: lu.z, n: [cu * lu.fuori, cv * lu.fuori, lu.alto] });
      } else {
        // la fessura che arriva allo spigolo del cubo: il bordo tondo dello spigolo (angolo `te`)
        // gira anche verso la fessura (angolo `ti`). Le due facce del pezzo fanno lo stesso
        // percorso, quindi combaciano sul piano a 45° e non sporge niente
        const g = esterni[a] ? f : 1 - f; // 0 = lato esterno, 1 = lato della fessura
        const te = Math.atan(giro) * Math.min(1, 2 - 2 * g);
        const ti = ((giro * Math.PI) / 2) * Math.min(1, 2 * g);
        const scende = z === undefined ? RACCORDO * (1 - Math.cos(ti)) : z;
        const r = SPIGOLO - scende;
        const x = MEZZO - SPIGOLO + r * Math.sin(te);
        const y = MEZZO - RACCORDO * (1 - Math.sin(ti));
        const nx = Math.cos(ti) * Math.sin(te);
        const ny = Math.sin(ti);
        const inU = q % 2 === 0 ? esterni[a] : esterni[b];
        punti.push({
          u: su * (inU ? x : y),
          v: sv * (inU ? y : x),
          z: SPIGOLO - r * Math.cos(te),
          n: [su * (inU ? nx : ny), sv * (inU ? ny : nx), Math.cos(ti) * Math.cos(te)],
          pieno: g === 0,
          // in fondo alla fessura, verso l'altra faccia, è buio: il suo colore non deve spuntare
          buio: Math.min(1, 1.8 * (te / (Math.PI / 4)) * Math.sin(ti)),
        });
      }
    }
  }
  return punti;
}

/** Tutte le facce colorate del cubo in una sola geometria. */
export function geometria(adesivi: Adesivo[], colori: Record<string, string>): BufferGeometry {
  const pos: number[] = [];
  const nor: number[] = [];
  const col: number[] = [];
  const idx: number[] = [];
  const N = new Vector3();
  const U = new Vector3();
  const V = new Vector3();
  const p = new Vector3();
  const n = new Vector3();
  const tinta = new Color();

  let seme = 7;
  const caso = () => {
    seme = (seme * 16807) % 2147483647;
    return (seme / 2147483647) * 2 - 1;
  };
  for (const s of adesivi) {
    N.set(...s.faccia);
    const asse = s.faccia.findIndex((x) => x !== 0);
    U.set(0, 0, 0).setComponent((asse + 1) % 3, 1);
    V.crossVectors(N, U);
    const centro = new Vector3(...s.pos);
    // un lato è esterno se da quella parte il cubo finisce
    const esterni = [U, V, U.clone().negate(), V.clone().negate()].map((d) => centro.dot(d) > 0.5);
    const raggio = ANGOLO[s.pos.filter((x) => x !== 0).length];
    const [storU, storV] = [caso() * STORTO, caso() * STORTO];
    const base = new Color(colori[s.colore]);

    const inizio = pos.length / 3;
    const quanti = 4 * (PASSI_ARCO + 1);
    for (const { giro, z, luce } of ANELLI) {
      tinta.copy(base).multiplyScalar(luce);
      for (const c of contorno(esterni, raggio, giro, z)) {
        p.copy(centro).addScaledVector(N, MEZZO - c.z).addScaledVector(U, c.u).addScaledVector(V, c.v);
        n.copy(N).multiplyScalar(c.n[2]).addScaledVector(U, c.n[0]).addScaledVector(V, c.n[1]);
        n.addScaledVector(U, storU + c.u * CURVA * 2 * c.n[2]).addScaledVector(V, storV + c.v * CURVA * 2 * c.n[2]).normalize();
        pos.push(p.x, p.y, p.z);
        nor.push(n.x, n.y, n.z);
        // lungo lo spigolo esterno il colore resta pieno
        const t = c.pieno ? base : tinta;
        // la faccia sotto non si vede mai da ferma: il suo bordo resta scuro, se no il colore spunta
        // come un filo lungo il profilo del cubo
        const sotto = s.faccia[1] < 0 ? Math.max(0, 1 - 4 * (1 - c.n[2]) - (giro > 0.3 ? 1 : 0)) : 1;
        const k = (1 - (c.buio ?? 0)) * sotto;
        col.push(t.r * k, t.g * k, t.b * k);
      }
    }
    // la faccia piatta, a ventaglio dal centro
    const c = pos.length / 3;
    p.copy(centro).addScaledVector(N, MEZZO);
    pos.push(p.x, p.y, p.z);
    n.copy(N).addScaledVector(U, storU).addScaledVector(V, storV).normalize();
    nor.push(n.x, n.y, n.z);
    col.push(base.r, base.g, base.b);
    for (let i = 0; i < quanti; i++) {
      const j = (i + 1) % quanti;
      idx.push(c, inizio + i, inizio + j);
      for (let k = 0; k < ANELLI.length - 1; k++) {
        const a = inizio + k * quanti;
        const b = a + quanti;
        idx.push(a + i, b + i, b + j, a + i, b + j, a + j);
      }
    }
  }
  const g = new BufferGeometry();
  g.setAttribute("position", new BufferAttribute(new Float32Array(pos), 3));
  g.setAttribute("normal", new BufferAttribute(new Float32Array(nor), 3));
  g.setAttribute("color", new BufferAttribute(new Float32Array(col), 3));
  g.setIndex(idx);
  return g;
}
