// Prova dei giri animati della riproduzione (src/lib/puzzle.ts), senza interfaccia.
//
//   cargo test -p lookahead-app --test giri      (da lookahead: scrive <build>/tmp/giri.json)
//   node tests/prova_giri.mjs [giri.json]        (da lookahead/app)
//
// I dati sono quelli veri del guscio Rust: modello, stati e giri di una ricostruzione per puzzle
// (cubi 2-4, Pyraminx, Skewb, Megaminx, Square-1). Per ogni mossa si calcola il fotogramma a
// t = 0, 0.5 e 1 con le stesse funzioni che usa l'anteprima:
//   t = 0    il disegno è quello dello stato di partenza;
//   t = 0.5  lo strato è a metà giro: pezzi rigidi, calotte sul piano del taglio, corpo senza buchi;
//   t = 1    il disegno è quello dello stato successivo.
// Il disegno si controlla con un canvas finto che registra i poligoni.
import { existsSync, readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { check, done } from "./ts.mjs";

const P = await import("../src/lib/puzzle.ts");

const here = dirname(fileURLToPath(import.meta.url));
const found = [process.argv[2], join(here, "../../target-agenti/tmp/giri.json"), join(here, "../../target/tmp/giri.json")].find((p) => p && existsSync(p));
if (!found) {
  console.error("giri.json non trovato: prima `cargo test -p lookahead-app --test giri`, oppure passa il file");
  process.exit(2);
}
const samples = JSON.parse(readFileSync(found, "utf8"));

// -- geometria ---------------------------------------------------------------------------------------
const sub = (a, b) => [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
const dot = (a, b) => a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
const cross = (a, b) => [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
const norm = (a) => Math.hypot(...a);
const dist = (a, b) => norm(sub(a, b));
const centroid = (points) => points.reduce((c, p) => [c[0] + p[0] / points.length, c[1] + p[1] / points.length, c[2] + p[2] / points.length], [0, 0, 0]);
/** Area di un poligono piano nello spazio. */
const area = (points) => {
  let sum = [0, 0, 0];
  for (let i = 1; i + 1 < points.length; i++) {
    const c = cross(sub(points[i], points[0]), sub(points[i + 1], points[0]));
    sum = [sum[0] + c[0], sum[1] + c[1], sum[2] + c[2]];
  }
  return norm(sum) / 2;
};
const samePoints = (a, b, eps) => a.length === b.length && a.every((p) => b.some((q) => dist(p, q) <= eps));

// -- un canvas finto: registra i poligoni riempiti (con contorno = corpo, senza = adesivo) -----------
function fakeCanvas() {
  const fills = [];
  let pathPoints = [];
  let last = null;
  const ctx = {
    fillStyle: "",
    strokeStyle: "",
    lineWidth: 1,
    lineJoin: "",
    beginPath: () => (pathPoints = []),
    moveTo: (x, y) => pathPoints.push([x, y]),
    lineTo: (x, y) => pathPoints.push([x, y]),
    closePath() {},
    fill() {
      last = null;
      if (pathPoints.length) fills.push((last = { points: pathPoints, fill: ctx.fillStyle, body: false }));
    },
    stroke() {
      if (last) last.body = true;
    },
    save() {},
    restore() {},
    translate() {},
    scale() {},
    arc() {},
    createRadialGradient: () => ({ addColorStop() {} }),
  };
  return { ctx, fills };
}

const [W, H] = [400, 320];
const FACES = ["#f00000", "#00e000", "#0000d0", "#c0c000", "#00b0b0", "#a000a0", "#909090", "#804000", "#408000", "#004080", "#800040", "#408080"];
const VIEWS = [P.viewMatrix(-35, 28), P.viewMatrix(140, -31), P.viewMatrix(63, 11)];

/** Gli adesivi disegnati: poligoni senza contorno, con il loro colore. */
function stickersDrawn(draw) {
  const { ctx, fills } = fakeCanvas();
  draw(ctx);
  check(fills.every((f) => f.points.every((p) => Number.isFinite(p[0]) && Number.isFinite(p[1]))), "coordinate finite nel disegno");
  return fills.filter((f) => !f.body);
}

/** Lo stesso colore, a meno di un'unità per canale (l'ombra si arrotonda a interi). */
function sameColor(a, b) {
  const [x, y] = [a.match(/\d+/g) ?? [], b.match(/\d+/g) ?? []];
  return x.length === 3 && y.length === 3 && x.every((v, i) => Math.abs(Number(v) - Number(y[i])) <= 1);
}

/** Gli stessi poligoni con gli stessi colori, in qualsiasi ordine (tolleranza in pixel). */
function sameDrawing(a, b, eps) {
  if (a.length !== b.length) return false;
  const free = [...b];
  for (const poly of a) {
    const i = free.findIndex((other) => sameColor(other.fill, poly.fill) && other.points.length === poly.points.length && poly.points.every((p) => other.points.some((q) => Math.hypot(p[0] - q[0], p[1] - q[1]) <= eps)));
    if (i < 0) return false;
    free.splice(i, 1);
  }
  return true;
}

// -- curva e durata ----------------------------------------------------------------------------------
check(P.easeInOut(0) === 0 && P.easeInOut(1) === 1 && Math.abs(P.easeInOut(0.5) - 0.5) < 1e-12, "curva: 0, 0.5, 1");
check(P.easeInOut(0.25) < 0.25 && P.easeInOut(0.75) > 0.75 && P.easeInOut(-1) === 0 && P.easeInOut(2) === 1, "curva: parte e arriva piano");
for (let i = 0, before = 0; i <= 100; i++) {
  const value = P.easeInOut(i / 100);
  check(value >= before, "curva crescente");
  before = value;
}
const quarter = { type: "layer", axis: [0, 1, 0], angle: -90, lower: 0.3, upper: null, sides: "" };
const half = { ...quarter, angle: 180 };
check(P.turnDuration(quarter, 1) >= 250 && P.turnDuration(quarter, 1) <= 400, "un quarto di giro dura tra 250 e 400 ms");
check(P.turnDuration(half, 1) > P.turnDuration(quarter, 1) && P.turnDuration(half, 1) <= 450, "il mezzo giro dura un po' di più");
check(Math.abs(P.turnDuration(quarter, 2) - P.turnDuration(quarter, 1) / 2) < 1e-9, "a velocità doppia dura la metà");
check(P.turnDuration({ type: "sq1", top: 0, bottom: 0, slash: true }, 1) === P.turnDuration(half, 1), "lo slash dura come un mezzo giro");
check(P.turnDuration(null, 1) === P.turnDuration(quarter, 1), "senza giro: come un quarto");

// -- modelli ad adesivi ------------------------------------------------------------------------------
function proveStickers(sample) {
  const { model, frames, turns, moves, puzzle } = sample;
  const solid = P.solidOf(model);
  const centers = model.stickers.map((s) => centroid(s.p3));
  const wholeArea = model.faces3.reduce((sum, face) => sum + area(face), 0);
  const draw = (colors, parts, R) => stickersDrawn((ctx) => P.draw3d(ctx, W, H, model, solid, R, colors, FACES, "#111111", parts));
  moves.forEach((move, i) => {
    const what = `${puzzle} mossa ${i} (${move})`;
    const turn = turns[i];
    check(turn?.type === "layer" && turn.sides.length === model.stickers.length, `${what}: giro di strato`);
    if (turn?.type !== "layer") return;
    const [before, after] = [frames[i].colors, frames[i + 1].colors];

    // t = 0: nessuna rotazione, ogni adesivo in un pezzo solo, corpo intero
    const start = P.turnFrame(model, turn, 0, solid);
    check(start.every((part) => !part.M || part.M.every((row, r) => row.every((v, c) => Math.abs(v - (r === c ? 1 : 0)) < 1e-12))), `${what}: a t = 0 non gira niente`);
    check(model.stickers.every((_, s) => start.filter((part) => !part.stickers || part.stickers[s]).length === 1), `${what}: ogni adesivo sta in un pezzo solo`);
    check(start.length === (turn.lower === null ? 1 : turn.upper === null ? 2 : 3), `${what}: numero di pezzi`);

    // t = 0.5: lo strato a metà giro
    const mid = P.turnFrame(model, turn, 0.5, solid);
    const moving = mid[0];
    const twice = P.mul(moving.M, moving.M);
    const full = P.turnFrame(model, turn, 1, solid)[0].M;
    check(twice.every((row, r) => row.every((v, c) => Math.abs(v - full[r][c]) < 1e-9)), `${what}: due mezzi giri fanno il giro intero`);
    check(mid.slice(1).every((part) => part.M === null), `${what}: gli altri pezzi stanno fermi`);
    // pezzi rigidi: girando, ogni punto resta alla stessa distanza dal centro e alla stessa quota sull'asse
    check(
      model.stickers.every((sticker, s) => {
        if (moving.stickers && !moving.stickers[s]) return true;
        return sticker.p3.every((p) => {
          const q = P.apply(moving.M, p);
          return Math.abs(norm(q) - norm(p)) < 1e-9 && Math.abs(dot(q, turn.axis) - dot(p, turn.axis)) < 1e-9;
        });
      }),
      `${what}: lo strato gira attorno al suo asse`,
    );
    if (turn.lower !== null) {
      // il taglio divide la superficie senza perderne e senza doppioni; ogni taglio ha le sue due calotte
      // le facce esterne tengono la normale del solido (lo stesso oggetto), le calotte ne hanno una loro
      const isCap = (face) => !solid.normals.includes(face.normal);
      const outer = mid.flatMap((part) => part.body.filter((face) => !isCap(face)));
      const caps = mid.flatMap((part) => part.body.filter(isCap));
      check(Math.abs(outer.reduce((sum, face) => sum + area(face.points), 0) - wholeArea) < 1e-6 * wholeArea, `${what}: le facce tagliate coprono tutto il puzzle`);
      check(caps.length === 2 * (turn.upper === null ? 1 : 2), `${what}: due calotte per taglio (trovate ${caps.length})`);
      for (const cap of caps) {
        const along = dot(cap.points[0], turn.axis);
        const offset = Math.abs(along - turn.lower) < 1e-6 ? turn.lower : turn.upper;
        check(cap.points.length >= 3 && cap.points.every((p) => Math.abs(dot(p, turn.axis) - offset) < 1e-6), `${what}: la calotta sta sul piano del taglio`);
        check(Math.abs(Math.abs(dot(cap.normal, turn.axis)) - 1) < 1e-9, `${what}: la calotta guarda lungo l'asse`);
        check(area(cap.points) > 0.05 * (wholeArea / model.faces3.length), `${what}: la calotta ha un'area`);
      }
      // la calotta del pezzo che gira guarda verso quello fermo, e viceversa
      const capOf = (part, offset) => part.body.find((face) => isCap(face) && Math.abs(dot(face.points[0], turn.axis) - offset) < 1e-6);
      check(dot(capOf(moving, turn.lower).normal, turn.axis) < 0 && dot(capOf(mid[1], turn.lower).normal, turn.axis) > 0, `${what}: verso delle calotte sotto`);
      if (turn.upper !== null) check(dot(capOf(moving, turn.upper).normal, turn.axis) > 0 && dot(capOf(mid[2], turn.upper).normal, turn.axis) < 0, `${what}: verso delle calotte sopra`);
      // ogni faccia del corpo sta dalla parte giusta dei piani
      mid.forEach((part, k) => {
        const [lo, hi] = k === 0 ? [turn.lower, turn.upper ?? Infinity] : k === 1 ? [-Infinity, turn.lower] : [turn.upper, Infinity];
        check(part.body.every((face) => face.points.every((p) => dot(p, turn.axis) >= lo - 1e-6 && dot(p, turn.axis) <= hi + 1e-6)), `${what}: il pezzo ${k} sta tra i suoi piani`);
        // e così i suoi adesivi: il piano passa dove gli adesivi si toccano, non in mezzo a uno
        check(
          model.stickers.every((sticker, s) => !part.stickers[s] || sticker.p3.every((p) => dot(p, turn.axis) >= lo - 3e-4 && dot(p, turn.axis) <= hi + 3e-4)),
          `${what}: nessun adesivo del pezzo ${k} a cavallo del taglio`,
        );
      });
    }

    // t = 1: ogni adesivo che gira cade su un adesivo, e i colori sono quelli dello stato successivo
    const next = [...before];
    let landed = true;
    model.stickers.forEach((sticker, s) => {
      if (turn.sides[s] !== "1") return;
      const target = P.apply(full, centers[s]);
      const j = centers.findIndex((c) => dist(c, target) < 2e-3);
      if (j < 0 || !samePoints(sticker.p3.map((p) => P.apply(full, p)), model.stickers[j].p3, 2e-3)) landed = false;
      else next[j] = before[s];
    });
    check(landed, `${what}: a t = 1 gli adesivi combaciano con quelli del modello`);
    check(next.every((color, s) => color === after[s]), `${what}: a t = 1 i colori sono quelli dello stato successivo`);

    // il disegno: a t ≈ 0 è quello di partenza, a t = 1 quello di arrivo, a metà ha gli stessi adesivi girati
    for (const R of i % 7 === 0 ? VIEWS : VIEWS.slice(0, 1)) {
      check(sameDrawing(draw(before, P.turnFrame(model, turn, 1e-9, solid), R), draw(before, null, R), 0.01), `${what}: disegno a t = 0`);
      check(sameDrawing(draw(before, P.turnFrame(model, turn, 1, solid), R), draw(after, null, R), 0.25), `${what}: disegno a t = 1`);
      const halfway = draw(before, mid, R);
      check(halfway.length > 0 && halfway.every((f) => FACES.some((c) => f.fill === P.shaded(c, 1) || f.fill.startsWith("rgb("))), `${what}: disegno a metà giro`);
    }
  });
}

// -- Square-1 ----------------------------------------------------------------------------------------
function proveSq1(sample) {
  const { frames, turns, moves } = sample;
  const flat = (pieces) => pieces.flatMap((piece) => piece.faces.flatMap((face) => face.points));
  const samePiece = (a, b) => a.faces.length === b.faces.length && a.faces.every((f) => b.faces.some((g) => f.fill === g.fill && samePoints(f.points, g.points, 3e-3)));
  const draw = (pieces, slashing, R) => stickersDrawn((ctx) => P.drawSq1(ctx, W, H, pieces, R, FACES, "#111111", slashing));
  const axis = [Math.sin((75 * Math.PI) / 180), 0, Math.cos((75 * Math.PI) / 180)];
  moves.forEach((move, i) => {
    const what = `sq1 mossa ${i} ${move}`;
    const turn = turns[i];
    check(turn?.type === "sq1", `${what}: giro dello Square-1`);
    if (turn?.type !== "sq1") return;
    const [before, after] = [frames[i].pieces, frames[i + 1].pieces];

    // t = 0: gli stessi pezzi
    const start = P.sq1TurnFrame(before, turn, 0);
    check(!start.slashing && start.pieces.every((piece, k) => piece === before[k]), `${what}: a t = 0 non si muove niente`);

    // t = 0.5: pezzi rigidi; gli strati girano attorno alla verticale, lo slash capovolge la metà destra
    const mid = P.sq1TurnFrame(before, turn, 0.5);
    check(mid.slashing === turn.slash, `${what}: ordine di disegno dello slash`);
    check(flat(mid.pieces).every((p, k) => Math.abs(norm(p) - norm(flat(before)[k])) < 1e-9), `${what}: pezzi rigidi a metà giro`);
    mid.pieces.forEach((piece, k) => {
      const moved = flat([piece]).some((p, n) => dist(p, flat([before[k]])[n]) > 1e-9);
      if (turn.slash) {
        check(moved === piece.right, `${what}: gira solo la metà destra`);
        if (piece.right) {
          check(Boolean(piece.up) && Math.abs(norm(piece.up) - 1) < 1e-9 && Math.abs(dot(piece.up, axis)) < 1e-9 && Math.abs(piece.up[1]) < 1e-9, `${what}: a metà slash il "su" della metà destra è orizzontale`);
          check(flat([piece]).every((p, n) => Math.abs(dot(p, axis) - dot(flat([before[k]])[n], axis)) < 1e-9), `${what}: lo slash gira attorno al suo asse`);
        }
      } else {
        const degrees = piece.layer === 0 ? turn.top : piece.layer === 2 ? turn.bottom : 0;
        check(moved === (degrees !== 0), `${what}: gira lo strato giusto`);
        check(flat([piece]).every((p, n) => Math.abs(p[1] - flat([before[k]])[n][1]) < 1e-9), `${what}: gli strati girano attorno alla verticale`);
      }
    });

    // t = 1: i pezzi sono quelli dello stato successivo, e così il disegno
    const end = P.sq1TurnFrame(before, turn, 1);
    const free = [...after];
    const all = end.pieces.every((piece) => {
      const k = free.findIndex((other) => samePiece(piece, other));
      if (k >= 0) free.splice(k, 1);
      return k >= 0;
    });
    check(all && free.length === 0, `${what}: a t = 1 i pezzi sono quelli dello stato successivo`);
    for (const R of VIEWS) {
      check(sameDrawing(draw(P.sq1TurnFrame(before, turn, 1e-9).pieces, false, R), draw(before, false, R), 0.01), `${what}: disegno a t = 0`);
      check(sameDrawing(draw(end.pieces, false, R), draw(after, false, R), 0.6), `${what}: disegno a t = 1`);
      check(draw(mid.pieces, mid.slashing, R).length > 0, `${what}: disegno a metà giro`);
    }
  });
}

const seen = [];
for (const sample of samples) {
  check(sample.frames.length === sample.moves.length + 1 && sample.turns.length === sample.moves.length, `${sample.puzzle}: uno stato in più delle mosse, un giro per mossa`);
  if (sample.model) proveStickers(sample);
  else proveSq1(sample);
  seen.push(`${sample.puzzle} ${sample.moves.length}`);
}
check(samples.length === 7, "sette puzzle con la ricostruzione");
console.log(`mosse provate: ${seen.join(", ")}`);
done("prova_giri");
