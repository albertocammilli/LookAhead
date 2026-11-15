// Disegno dei puzzle: forme e stati arrivano dal guscio (src-tauri/src/preview.rs), qui si
// scelgono i colori e si proietta la vista 3D. Il porting di ui/puzzle_view.py.
import { invoke } from "@tauri-apps/api/core";
import type { Settings } from "./api";

export type P2 = [number, number];
export type P3 = [number, number, number];
export type M3 = [P3, P3, P3];

export type Model = {
  kind: string;
  stickers: { face: number; p2: P2[]; p3: P3[] }[];
  faces2: P2[][];
  faces3: P3[][];
  view: [number, number];
};

export type Shape =
  | { shape: "polygon"; points: P2[]; fill: string; stroke: boolean }
  | { shape: "circle"; c: P2; r: number; fill: string; stroke: boolean };

export type Piece3 = { faces: { points: P3[]; fill: string }[]; right: boolean; layer: number };

export type Preview =
  | { type: "stickers"; colors: number[] }
  | { type: "shapes"; width: number; height: number; shapes: Shape[]; pieces: Piece3[] };

const models = new Map<string, Promise<Model | null>>();

/** La forma di un puzzle ad adesivi (chiesta una volta sola); `null` per Square-1 e Clock. */
export function loadModel(puzzle: string): Promise<Model | null> {
  let model = models.get(puzzle);
  if (!model) {
    model = invoke<Model | null>("puzzle_model", { puzzle });
    models.set(puzzle, model);
  }
  return model;
}

export const loadPreview = (puzzle: string, scramble: string) => invoke<Preview>("puzzle_preview", { puzzle, scramble });

// -- colori ----------------------------------------------------------------------------------------

const MINX_FACES = ["U", "BL", "BR", "R", "F", "L", "D", "DR", "DBR", "B", "DBL", "DL"];

/** Colori delle facce nell'ordine del modello, più il corpo del puzzle. */
export function faceColors(puzzle: string, settings: Settings): { faces: string[]; body: string } {
  const colors = (settings.puzzle_colors ?? {}) as Record<string, string>;
  const pick = (prefix: string, names: string[]) => names.map((f) => colors[`${prefix}_${f}`] ?? "#888888");
  const body = colors.puzzle_body ?? "#111111";
  if (puzzle === "pyraminx") return { faces: pick("pyra", [..."FLRD"]), body };
  if (puzzle === "megaminx") return { faces: pick("minx", MINX_FACES), body };
  if (puzzle === "clock") return { faces: pick("clock", ["front", "back"]), body };
  // Square-1 come TNoodle: il cubo girato con x2 y (giallo sopra, rosso davanti, verde a destra)
  if (puzzle === "sq1") return { faces: pick("cube", [..."DFRUBL"]), body };
  return { faces: pick(puzzle === "skewb" ? "skewb" : "cube", [..."URFDLB"]), body };
}

function rgb(hex: string): P3 {
  const h = hex.replace("#", "");
  const n = parseInt(h.length === 3 ? [...h].map((c) => c + c).join("") : h, 16);
  return [(n >> 16) & 255, (n >> 8) & 255, n & 255];
}

/** Il colore moltiplicato per `k` (ombreggiatura). */
export function shaded(hex: string, k: number): string {
  const [r, g, b] = rgb(hex);
  const c = (v: number) => Math.round(Math.min(255, v * k));
  return `rgb(${c(r)} ${c(g)} ${c(b)})`;
}

/** Il colore di una figura: `f3` faccia, `d3` faccia più scura, `body`, oppure un colore fisso. */
export function fillColor(fill: string, faces: string[], body: string): string {
  if (fill === "body" || fill === "") return body;
  if (fill.startsWith("#")) return fill;
  const face = faces[Number(fill.slice(1))] ?? "#888888";
  return fill[0] === "d" ? shaded(face, 1 / 1.6) : face;
}

// -- matrici -----------------------------------------------------------------------------------------

const rad = (deg: number) => (deg * Math.PI) / 180;

export function rotX(deg: number): M3 {
  const [c, s] = [Math.cos(rad(deg)), Math.sin(rad(deg))];
  return [
    [1, 0, 0],
    [0, c, -s],
    [0, s, c],
  ];
}

export function rotY(deg: number): M3 {
  const [c, s] = [Math.cos(rad(deg)), Math.sin(rad(deg))];
  return [
    [c, 0, s],
    [0, 1, 0],
    [-s, 0, c],
  ];
}

export function mul(a: M3, b: M3): M3 {
  const out = [
    [0, 0, 0],
    [0, 0, 0],
    [0, 0, 0],
  ] as M3;
  for (let i = 0; i < 3; i++) for (let j = 0; j < 3; j++) out[i][j] = a[i][0] * b[0][j] + a[i][1] * b[1][j] + a[i][2] * b[2][j];
  return out;
}

export const apply = (m: M3, v: P3): P3 => [
  m[0][0] * v[0] + m[0][1] * v[1] + m[0][2] * v[2],
  m[1][0] * v[0] + m[1][1] * v[1] + m[1][2] * v[2],
  m[2][0] * v[0] + m[2][1] * v[1] + m[2][2] * v[2],
];

/** Orientamento dato da rotazione orizzontale e inclinazione (vista iniziale). */
export const viewMatrix = (yaw: number, pitch: number) => mul(rotX(pitch), rotY(yaw));

const sub = (a: P3, b: P3): P3 => [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
const dot = (a: P3, b: P3) => a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
const cross = (a: P3, b: P3): P3 => [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
const norm = (a: P3) => Math.hypot(a[0], a[1], a[2]);
const unit = (a: P3): P3 => {
  const n = norm(a) || 1;
  return [a[0] / n, a[1] / n, a[2] / n];
};

function centroid(points: P3[]): P3 {
  const c: P3 = [0, 0, 0];
  for (const p of points) for (let i = 0; i < 3; i++) c[i] += p[i] / points.length;
  return c;
}

/** Riporta la matrice a una rotazione pura: sommando tante piccole rotazioni si deformerebbe. */
export function orthonormal(m: M3): M3 {
  const x = unit(m[0]);
  const y = unit(sub(m[1], [x[0] * dot(m[1], x), x[1] * dot(m[1], x), x[2] * dot(m[1], x)]));
  return [x, y, cross(x, y)];
}

// -- frecce: la faccia successiva davanti ------------------------------------------------------------

/** Una faccia: normale verso l'esterno e le direzioni "in su" che la tengono dritta. */
export type FaceFrame = { normal: P3; ups: P3[] };

/** Per ogni faccia la normale e i modi di tenerla dritta (verso il centro di ogni lato e il
 *  contrario: lati orizzontali per i quadrati, punta in su o in giù per i triangoli). */
export function faceFrames(model: Model): FaceFrame[] {
  return model.faces3.map((poly) => {
    const center = centroid(poly);
    let normal = unit(cross(sub(poly[1], poly[0]), sub(poly[2], poly[0])));
    if (dot(normal, center) < 0) normal = [-normal[0], -normal[1], -normal[2]];
    const ups: P3[] = [];
    poly.forEach((point, i) => {
      const next = poly[(i + 1) % poly.length];
      const mid: P3 = [(point[0] + next[0]) / 2 - center[0], (point[1] + next[1]) / 2 - center[1], (point[2] + next[2]) / 2 - center[2]];
      for (const sign of [1, -1]) {
        const u: P3 = [mid[0] * sign, mid[1] * sign, mid[2] * sign];
        const along = dot(u, normal);
        ups.push(unit([u[0] - along * normal[0], u[1] - along * normal[1], u[2] - along * normal[2]]));
      }
    });
    return { normal, ups };
  });
}

const TURN_SIDE: Record<string, P3> = { right: [1, 0, 0], left: [-1, 0, 0], up: [0, 1, 0], down: [0, -1, 0] };

/** L'orientamento con la faccia successiva nella direzione della freccia perfettamente davanti e
 *  dritta; `null` se da quella parte non c'è una faccia. Con → arriva la faccia di destra. */
export function facingTarget(frames: FaceFrame[], R: M3, direction: string): M3 | null {
  const side = TURN_SIDE[direction];
  if (!side) return null;
  let best: { score: number; frame: FaceFrame } | null = null;
  for (const frame of frames) {
    const seen = apply(R, frame.normal);
    if (seen[2] > 0.9999) continue; // è già davanti: si passa alla successiva
    const along = dot(seen, side);
    if (along <= 0.05) continue;
    // la faccia più spostata da quella parte, preferendo quelle già visibili
    const score = along + 0.5 * seen[2];
    if (!best || score > best.score) best = { score, frame };
  }
  if (!best) return null;
  const n = best.frame.normal;
  // tra le posizioni "dritte" la più vicina all'orientamento attuale (giro più corto)
  let target: M3 | null = null;
  let closest = -Infinity;
  for (const up of best.frame.ups) {
    const candidate: M3 = [cross(up, n), up, n];
    let trace = 0;
    for (let i = 0; i < 3; i++) for (let j = 0; j < 3; j++) trace += candidate[i][j] * R[i][j];
    if (trace > closest) [closest, target] = [trace, candidate];
  }
  return target;
}

const transpose = (m: M3): M3 => [
  [m[0][0], m[1][0], m[2][0]],
  [m[0][1], m[1][1], m[2][1]],
  [m[0][2], m[1][2], m[2][2]],
];

/** Rotazione di `deg` gradi attorno a un asse qualsiasi (formula di Rodrigues). */
export function rotAxis(axis: P3, deg: number): M3 {
  const [x, y, z] = axis;
  const [c, s] = [Math.cos(rad(deg)), Math.sin(rad(deg))];
  const k = 1 - c;
  return [
    [c + x * x * k, x * y * k - z * s, x * z * k + y * s],
    [y * x * k + z * s, c + y * y * k, y * z * k - x * s],
    [z * x * k - y * s, z * y * k + x * s, c + z * z * k],
  ];
}

/** Il giro più corto da `from` a `to`: asse e angolo in gradi. */
export function turnBetween(from: M3, to: M3): { axis: P3; deg: number } {
  const m = mul(to, transpose(from));
  const angle = Math.acos(Math.max(-1, Math.min(1, (m[0][0] + m[1][1] + m[2][2] - 1) / 2)));
  if (angle < 1e-9) return { axis: [0, 1, 0], deg: 0 };
  let axis: P3;
  if (Math.PI - angle < 1e-6) {
    // mezzo giro: l'asse è la colonna più lunga di (m + I) / 2
    const columns: P3[] = [0, 1, 2].map((j) => [(m[0][j] + (j === 0 ? 1 : 0)) / 2, (m[1][j] + (j === 1 ? 1 : 0)) / 2, (m[2][j] + (j === 2 ? 1 : 0)) / 2] as P3);
    axis = columns.reduce((a, b) => (norm(b) > norm(a) ? b : a));
  } else {
    axis = [m[2][1] - m[1][2], m[0][2] - m[2][0], m[1][0] - m[0][1]];
  }
  return { axis: unit(axis), deg: (angle * 180) / Math.PI };
}

// -- vista 3D --------------------------------------------------------------------------------------

// luce dall'alto a sinistra, davanti: le facce di sbieco scuriscono appena
const LIGHT = unit([-0.38, 0.62, 0.69]);
const SHADE_MIN = 0.76;

function faceShade(normal: P3): number {
  const facing = Math.max(0, normal[2]);
  const lit = Math.max(0, dot(normal, LIGHT));
  return SHADE_MIN + (1 - SHADE_MIN) * (0.45 * facing + 0.55 * lit) ** 0.8;
}

function path(ctx: CanvasRenderingContext2D, points: P2[]) {
  ctx.beginPath();
  points.forEach(([x, y], i) => (i ? ctx.lineTo(x, y) : ctx.moveTo(x, y)));
  ctx.closePath();
}

function shadow(ctx: CanvasRenderingContext2D, w: number, h: number, radius: number, scale: number) {
  const [cx, cy, r] = [w / 2, h / 2 + radius * scale * 0.98, radius * scale * 0.95];
  ctx.save();
  ctx.translate(cx, cy);
  ctx.scale(1, 0.22);
  const g = ctx.createRadialGradient(0, 0, 0, 0, 0, r);
  g.addColorStop(0, "rgb(0 0 0 / 0.43)");
  g.addColorStop(1, "rgb(0 0 0 / 0)");
  ctx.fillStyle = g;
  ctx.beginPath();
  ctx.arc(0, 0, r, 0, Math.PI * 2);
  ctx.fill();
  ctx.restore();
}

export type Solid = { radius: number; normals: P3[]; centers: P3[] };

/** Raggio, normali esterne e centri delle facce: si calcolano una volta per modello. */
export function solidOf(model: Model): Solid {
  const radius = Math.max(...model.faces3.flat().map(norm));
  const centers = model.faces3.map(centroid);
  const normals = model.faces3.map((poly, i) => {
    const n = unit(cross(sub(poly[1], poly[0]), sub(poly[2], poly[0])));
    return dot(n, centers[i]) > 0 ? n : ([-n[0], -n[1], -n[2]] as P3);
  });
  return { radius, normals, centers };
}

/** Il modello ad adesivi girato con `R`: corpo, poi gli adesivi delle facce che si vedono. */
export function draw3d(ctx: CanvasRenderingContext2D, w: number, h: number, model: Model, solid: Solid, R: M3, state: number[], faces: string[], body: string) {
  const cam = solid.radius * 4.2;
  const scale = Math.min(w, h) / (2.3 * solid.radius);
  shadow(ctx, w, h, solid.radius, scale);
  const eye: P3 = [0, 0, cam];
  const proj = (v: P3): P2 => {
    const f = cam / (cam - v[2]);
    return [w / 2 + v[0] * f * scale, h / 2 - v[1] * f * scale];
  };
  const normals = solid.normals.map((n) => apply(R, n));
  const visible = normals.map((n, i) => dot(n, sub(eye, apply(R, solid.centers[i]))) > 0);
  ctx.lineJoin = "round";
  ctx.lineWidth = 2;
  ctx.strokeStyle = ctx.fillStyle = body;
  model.faces3.forEach((poly, i) => {
    if (!visible[i]) return;
    path(ctx, poly.map((v) => proj(apply(R, v))));
    ctx.fill();
    ctx.stroke();
  });
  const k = model.kind === "pyraminx" ? 0.15 : 0.11;
  const shades = normals.map(faceShade);
  model.stickers.forEach((sticker, i) => {
    if (!visible[sticker.face]) return;
    const rotated = sticker.p3.map((v) => apply(R, v));
    const c = centroid(rotated);
    path(ctx, rotated.map((v) => proj([v[0] + (c[0] - v[0]) * k, v[1] + (c[1] - v[1]) * k, v[2] + (c[2] - v[2]) * k])));
    ctx.fillStyle = shaded(faces[state[i]] ?? "#888888", shades[sticker.face]);
    ctx.fill();
  });
}

const SQ1_LAYER = 0.28;
const SQ1_CAMERA = Math.sqrt(3) * 4.2;
// asse orizzontale di "/" (perpendicolare al taglio): la metà destra sta dalla sua parte
const SQ1_TWIST_AXIS: P3 = [Math.sin(rad(75)), 0, Math.cos(rad(75))];

/** Ordine di disegno di uno strato (0 sopra, 1 centro, 2 sotto) per chi guarda da `height`. */
function layerRank(layer: number, height: number): number {
  if (height > SQ1_LAYER) return [2, 1, 0][layer]; // da sopra: sotto, centro, sopra
  if (height < -SQ1_LAYER) return layer; // da sotto: sopra, centro, sotto
  return [0, 2, 1][layer]; // di lato: sopra e sotto, poi il centro
}

/** Lo Square-1 girato con `R`. L'ordine usa i piani che separano davvero i pezzi: la profondità
 *  dei baricentri sbaglia con le due metà grandi dello strato centrale. */
export function drawSq1(ctx: CanvasRenderingContext2D, w: number, h: number, pieces: Piece3[], R: M3, faces: string[], body: string) {
  const cam = SQ1_CAMERA;
  const scale = Math.min(w, h) / (2.4 * Math.sqrt(3));
  shadow(ctx, w, h, Math.sqrt(3), scale);
  const proj = (v: P3): P2 => {
    const f = cam / (cam - v[2]);
    return [w / 2 + v[0] * f * scale, h / 2 - v[1] * f * scale];
  };
  // chi guarda, nel riferimento del puzzle: la trasposta di R per (0, 0, cam)
  const eye: P3 = [R[2][0] * cam, R[2][1] * cam, R[2][2] * cam];
  const rightNear = dot(eye, SQ1_TWIST_AXIS) > 0;
  const ordered = pieces
    .map((piece) => {
      const rotated = piece.faces.map((face) => ({ points: face.points.map((v) => apply(R, v)), fill: face.fill }));
      const depth = rotated.reduce((sum, face) => sum + centroid(face.points)[2], 0) / rotated.length;
      const nearHalf = Number(piece.right === rightNear);
      return { key: [layerRank(piece.layer, eye[1]), piece.layer === 1 ? nearHalf : 0, depth], rotated };
    })
    .sort((a, b) => a.key[0] - b.key[0] || a.key[1] - b.key[1] || a.key[2] - b.key[2]);
  ctx.lineJoin = "round";
  for (const { rotated } of ordered) {
    for (const face of rotated) {
      const n = cross(sub(face.points[1], face.points[0]), sub(face.points[2], face.points[0]));
      const c = centroid(face.points);
      if (dot(n, sub([0, 0, cam], c)) <= 0) continue;
      ctx.lineWidth = 1.2;
      ctx.strokeStyle = ctx.fillStyle = body;
      path(ctx, face.points.map(proj));
      ctx.fill();
      ctx.stroke();
      if (!face.fill) continue;
      const shade = 0.72 + 0.28 * Math.max(0, unit(n)[2]);
      path(ctx, face.points.map((v) => proj([v[0] + (c[0] - v[0]) * 0.1, v[1] + (c[1] - v[1]) * 0.1, v[2] + (c[2] - v[2]) * 0.1])));
      ctx.fillStyle = shaded(fillColor(face.fill, faces, body), shade);
      ctx.fill();
    }
  }
}

/** Il poligono ristretto verso il suo centro di `k` (spazio tra gli adesivi). */
export function shrink(points: P2[], k: number): P2[] {
  const cx = points.reduce((s, p) => s + p[0], 0) / points.length;
  const cy = points.reduce((s, p) => s + p[1], 0) / points.length;
  return points.map(([x, y]) => [x + (cx - x) * k, y + (cy - y) * k]);
}
