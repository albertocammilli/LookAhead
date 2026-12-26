import {
  BoxGeometry,
  CanvasTexture,
  Color,
  DirectionalLight,
  DoubleSide,
  Euler,
  Group,
  Matrix4,
  Mesh,
  MeshBasicMaterial,
  MeshPhysicalMaterial,
  NeutralToneMapping,
  PerspectiveCamera,
  PlaneGeometry,
  PMREMGenerator,
  Scene,
  SRGBColorSpace,
  Vector3,
  WebGLRenderer,
} from "three";
import { FONDO, geometria } from "./pezzi.ts";
import { mescola, type Colore } from "./mosse.ts";

const COLORI: Record<Colore, string> = { U: "#ffffff", D: "#ffe000", F: "#00c93c", B: "#0048ff", R: "#ee0a1e", L: "#ff7300" };

/** Molla ad ammortizzamento critico: niente rimbalzo, e si può invertire a metà senza strappi. */
class Molla {
  valore: number;
  velocita = 0;
  meta: number;
  risposta: number;
  constructor(valore: number, risposta: number) {
    this.valore = this.meta = valore;
    this.risposta = risposta;
  }
  passo(dt: number): void {
    const w = (2 * Math.PI) / this.risposta;
    const d = this.valore - this.meta;
    const k = (this.velocita + w * d) * dt;
    const e = Math.exp(-w * dt);
    this.valore = this.meta + (d + k) * e;
    this.velocita = (this.velocita - w * k) * e;
  }
  get ferma(): boolean {
    return Math.abs(this.valore - this.meta) < 0.0004 && Math.abs(this.velocita) < 0.002;
  }
  arriva(): void {
    this.valore = this.meta;
    this.velocita = 0;
  }
}

function costruisci(scramble: string): Group {
  const plastica = new MeshPhysicalMaterial({ vertexColors: true, roughness: 0.5, specularIntensity: 0.4, clearcoat: 1, clearcoatRoughness: 0.035 });
  // un nocciolo scuro: dalle fessure non si vede attraverso
  const lato = 2 * (1.5 - FONDO);
  const nocciolo = new Mesh(new BoxGeometry(lato, lato, lato), new MeshBasicMaterial({ color: "#040405" }));
  const cubo = new Group();
  cubo.add(new Mesh(geometria(mescola(scramble), COLORI), plastica), nocciolo);
  return cubo;
}

const CAMPO = 32;
const DISTANZA = 9;
/** Inclinazione e giro con cui lo spigolo tra due facce guarda verso di noi, come nel bozzetto. */
const INCLINA = 0.5;
const GIRA = -Math.PI / 4;

/** Una lama di luce vista di taglio: bordi morbidi, più forte da un lato. */
function lama(): CanvasTexture {
  const c = document.createElement("canvas");
  c.width = 4;
  c.height = 256;
  const g = c.getContext("2d")!;
  const l = g.createLinearGradient(0, 0, 0, 256);
  l.addColorStop(0, "rgb(255 255 255 / 0)");
  l.addColorStop(0.3, "rgb(255 255 255 / 1)");
  l.addColorStop(0.55, "rgb(255 255 255 / 0.6)");
  l.addColorStop(1, "rgb(255 255 255 / 0)");
  g.fillStyle = l;
  g.fillRect(0, 0, 4, 256);
  return new CanvasTexture(c);
}

/** Lo studio che si specchia nella lacca UV. Le facce sono piatte, quindi riflettono solo una
 *  piccola zona: ogni lama si disegna dov'è che si deve vedere, da un punto all'altro dello
 *  schermo (x dal centro e y verso l'alto, in altezze di finestra), e la si mette dove la faccia
 *  la riflette davvero. Il resto è buio e lascia pieni i colori. */
function studio(): Scene {
  const s = new Scene();
  const mappa = lama();
  const occhio = 1 / (2 * Math.tan((CAMPO * Math.PI) / 360));
  const posa = new Euler(INCLINA, GIRA, 0);
  const DESTRA = new Vector3(1, 0, 0).applyEuler(posa);
  const SINISTRA = new Vector3(0, 0, 1).applyEuler(posa);
  const DAVANTI = 10;
  const riflesso = (faccia: Vector3, x: number, y: number) => new Vector3(x, y, -occhio).normalize().reflect(faccia).multiplyScalar(DAVANTI);
  const metti = (faccia: Vector3, da: [number, number], a: [number, number], largo: number, colore: string, forza: number) => {
    const p = riflesso(faccia, ...da);
    const q = riflesso(faccia, ...a);
    const lungo = q.clone().sub(p);
    const centro = p.clone().add(q).multiplyScalar(0.5);
    const fuori = centro.clone().negate().normalize();
    const asse = lungo.clone().normalize();
    const traverso = new Vector3().crossVectors(fuori, asse);
    const m = new Mesh(
      new PlaneGeometry(lungo.length(), (largo / occhio) * DAVANTI),
      new MeshBasicMaterial({ color: new Color(colore).multiplyScalar(forza), map: mappa, transparent: true, side: DoubleSide, depthWrite: false }),
    );
    m.applyMatrix4(new Matrix4().makeBasis(asse, traverso, fuori).setPosition(centro));
    s.add(m);
  };
  s.background = new Color("#0c0c10");
  // una luce sola, da destra: le lame si vedono solo su questa faccia
  metti(DESTRA, [0.2, 0.62], [0.52, 0.0], 0.15, "#ffffff", 8);
  metti(DESTRA, [0.4, 0.62], [0.66, 0.1], 0.05, "#ffffff", 9);
  // la faccia sinistra è in ombra: specchia solo l'arancio del fondo, lungo il bordo basso
  metti(SINISTRA, [0.1, -0.02], [-0.95, 0.5], 0.24, "#ff4a10", 3.4);
  // sopra e davanti, per gli spigoli arrotondati
  const pannello = (w: number, h: number, x: number, y: number, z: number, forza: number) => {
    const m = new Mesh(new PlaneGeometry(w, h), new MeshBasicMaterial({ color: new Color(forza, forza, forza), side: DoubleSide }));
    m.position.set(x, y, z);
    m.lookAt(0, 0, 0);
    s.add(m);
  };
  pannello(8, 3, 6, 8, 2, 5);
  pannello(1.2, 9, 3, -3, 10, 4);
  return s;
}

const SPIGOLO = new Vector3(1.5, -1.5, 1.5);

export interface CuboInScena {
  mostra(si: boolean): void;
}

/** `calmo` = meno movimento: niente volo, la dissolvenza la fa il CSS. */
export function monta(ospite: HTMLElement, scramble: string, visibile: boolean, calmo: boolean): CuboInScena {
  const disegna = new WebGLRenderer({ antialias: true, alpha: true, powerPreference: "high-performance" });
  disegna.outputColorSpace = SRGBColorSpace;
  disegna.toneMapping = NeutralToneMapping;
  disegna.toneMappingExposure = 1;
  const tela = disegna.domElement;

  const scena = new Scene();
  const pmrem = new PMREMGenerator(disegna);
  scena.environment = pmrem.fromScene(studio(), 0.009, 0.1, 100, { size: 512 }).texture;
  scena.environmentIntensity = 1;
  pmrem.dispose();
  // la luce principale viene da destra; l'altra serve solo a non perdere i colori in ombra
  const chiave = new DirectionalLight("#ffffff", 3.1);
  chiave.position.set(7, -0.6, 3.2);
  const riempi = new DirectionalLight("#fff6ee", 1.7);
  riempi.position.set(-3, -1, 7);
  scena.add(chiave, riempi);

  const cubo = costruisci(scramble);
  scena.add(cubo);
  const camera = new PerspectiveCamera(CAMPO, 1, 0.1, 60);

  const vicino = new Vector3();
  let scala = 1;
  function misura(): void {
    const w = ospite.clientWidth;
    const h = ospite.clientHeight;
    if (!w || !h) return;
    disegna.setPixelRatio(Math.min(devicePixelRatio, 2));
    disegna.setSize(w, h, false);
    camera.aspect = w / h;
    camera.updateProjectionMatrix();
    // lato di un pezzo in pixel vicino allo spigolo, e punto in cui cade la punta
    const lato = Math.max(Math.min(0.345 * w, 0.82 * h), 0.21 * h);
    const pixelPerUnita = h / (2 * DISTANZA * Math.tan((CAMPO * Math.PI) / 360));
    scala = lato / pixelPerUnita;
    vicino.set(0, (0.5 - (h <= 432 ? 0.34 : h <= 752 ? 0.45 : w < h ? 0.45 : 0.475)) * 2 * DISTANZA * Math.tan((CAMPO * Math.PI) / 360), -DISTANZA);
    chiedi();
  }

  // 0 = al suo posto, 1 = volato via verso l'alto
  const via = new Molla(calmo && visibile ? 0 : 1, 1.15);
  const mouseX = new Molla(0, 0.9);
  const mouseY = new Molla(0, 0.9);
  via.meta = visibile ? 0 : 1;

  const punta = new Vector3();
  function posa(): void {
    const t = via.valore;
    // la punta resta ancorata mentre il mouse inclina appena il cubo
    cubo.scale.setScalar(scala);
    cubo.rotation.set(INCLINA + mouseY.valore * 0.05, GIRA + mouseX.valore * 0.09, 0);
    punta.copy(SPIGOLO).multiplyScalar(scala).applyEuler(cubo.rotation);
    cubo.position.copy(vicino).sub(punta);
    // via: prima comincia a rotolare, poi prende velocità verso l'alto; tornando fa la stessa strada
    cubo.position.y += Math.max(0, t) ** 1.6 * scala * 4.6;
    cubo.rotation.x -= t * 2.3;
    cubo.rotation.y -= t * 2;
  }

  let prima = 0;
  let richiesto = 0;
  function giro(ora: number): void {
    richiesto = 0;
    const dt = Math.min((ora - prima) / 1000, 1 / 30);
    prima = ora;
    const molle = [via, mouseX, mouseY];
    for (const m of molle) m.passo(dt);
    // oltre il bordo da un pezzo: la coda della molla non serve disegnarla
    if (via.meta === 1 && via.valore > 0.85) via.arriva();
    const ferme = molle.every((m) => m.ferma);
    if (ferme) for (const m of molle) m.arriva();
    posa();
    disegna.render(scena, camera);
    tela.style.visibility = via.valore >= 1 ? "hidden" : "";
    // da fermo non si disegna più niente
    if (!ferme) richiesto = requestAnimationFrame(giro);
  }
  function chiedi(): void {
    if (richiesto) return;
    prima = performance.now();
    richiesto = requestAnimationFrame(giro);
  }

  if (!calmo && matchMedia("(hover: hover) and (pointer: fine)").matches) {
    addEventListener(
      "pointermove",
      (e) => {
        if (via.meta === 1) return;
        mouseX.meta = (e.clientX / innerWidth) * 2 - 1;
        mouseY.meta = (e.clientY / innerHeight) * 2 - 1;
        chiedi();
      },
      { passive: true },
    );
  }

  ospite.append(tela);
  new ResizeObserver(misura).observe(ospite);
  misura();

  return {
    mostra(si) {
      if (calmo) {
        via.meta = 0;
        return;
      }
      via.risposta = si ? 0.95 : 1.55;
      via.meta = si ? 0 : 1;
      chiedi();
    },
  };
}
