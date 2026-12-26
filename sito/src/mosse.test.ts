import assert from "node:assert/strict";
import { test } from "node:test";
import { mescola, risolto, type Adesivo, type Vettore } from "./mosse.ts";

const leggi = (s: Adesivo[], f: Vettore, punti: Vettore[]) =>
  punti.map((p) => s.find((a) => a.faccia.join() === f.join() && a.pos.join() === p.join())!.colore).join("");

test("lo stesso scramble dà il cubo disegnato dall'app (schermata scuro/chiaro)", () => {
  const s = mescola("D R2 F2 D U B2 R2 B' L D2 U' L2 R2 F2 L2 B' L F U");
  const righe = [1, 0, -1];
  const davanti = righe.map((y) => leggi(s, [0, 0, 1], [-1, 0, 1].map((x) => [x, y, 1] as const)));
  const destra = righe.map((y) => leggi(s, [1, 0, 0], [1, 0, -1].map((z) => [1, y, z] as const)));
  assert.deepEqual(davanti, ["BRB", "UFF", "RDU"]);
  assert.deepEqual(destra, ["DRB", "LRU", "FFB"]);
});

test("sei volte R U R' U' torna risolto", () => {
  const chiave = (s: Adesivo[]) => s.map((a) => `${a.pos}|${a.faccia}|${a.colore}`).sort();
  assert.deepEqual(chiave(mescola(Array(6).fill("R U R' U'").join(" "))), chiave(risolto()));
});
