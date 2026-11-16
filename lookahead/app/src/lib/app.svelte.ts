// Lo stato dell'interfaccia, condiviso da tutti i componenti, e le azioni che lo cambiano.
// I conti li fa il guscio Rust: qui arrivano testi già pronti e si tiene solo ciò che serve
// a mostrarli (cosa è selezionato, quale scheda è aperta, quale finestra è a schermo).
import { listen } from "@tauri-apps/api/event";
import { api, type AudioStatus, type AverageDetail, type Boot, type ChartData, type Display, type GoalForm, type GoalView, type KeyOut, type Patch, type ProfileCard, type ReconView, type RoundSummary, type RoundView, type Row, type ScrambleInfo, type SessionInfo, type SessionState, type Settings, type Space, type TimerOut, type TrainingInfo } from "./api";
import { text, type TextKey } from "./i18n";
import type { Preview, Turn } from "./puzzle";
import { beep, say } from "./sounds";
import { motionMs } from "./theme";

/** Una domanda all'utente in una finestra dell'app (mai `window.prompt` / `confirm`). */
export type Question = {
  title: string;
  text?: string;
  /** Con un valore iniziale la finestra chiede un testo. */
  input?: string;
  confirm: string;
  danger?: boolean;
  resolve: (answer: string | null) => void;
};

/**
 * Un'immagine arrivata come data URL diventa un indirizzo `blob:` corto: oltre i 2 MB un data
 * URL non entra in una variabile CSS (lo sfondo spariva senza errori).
 */
function blobUrl(dataUrl: string): string {
  const match = /^data:([^;,]+);base64,(.*)$/s.exec(dataUrl);
  if (!match) return dataUrl;
  const text = atob(match[2]);
  const bytes = new Uint8Array(text.length);
  for (let i = 0; i < text.length; i++) bytes[i] = text.charCodeAt(i);
  return URL.createObjectURL(new Blob([bytes], { type: match[1] }));
}

/** Quanto dura l'uscita di un avviso (record e avviso in basso): la `--normal` di `app.css`. */
const NOTICE_OUT_MS = 200;

class App {
  boot = $state<Boot | null>(null);
  settings = $state<Settings>({});
  sessions = $state<SessionInfo[]>([]);
  session = $state<SessionState | null>(null);
  display = $state<Display>({ text: "", tone: "timer_idle" });
  timerState = $state("idle");
  selected = $state<string | null>(null);
  /** La scheda aperta sotto il dettaglio della solve: statistiche o "Il tuo spazio". */
  tab = $state<"stats" | "space">("stats");
  /** L'avviso breve in basso, con un'eventuale azione ("Annulla"). */
  toast = $state<{ text: string; action?: { label: string; run: () => void }; leaving: boolean } | null>(null);
  /** Quanti menu a comparsa sono aperti: finché ce n'è uno i tasti non vanno al timer. */
  menus = $state(0);
  /** L'immagine di sfondo (data URL), se scelta. */
  bgImage = $state("");
  /** Nome, bio e immagine del profilo. */
  profile = $state<ProfileCard>({ name: "", bio: "", image: "" });
  /** L'ora, aggiornata ogni secondo mentre si vede un conto alla rovescia. */
  clock = $state(Date.now());
  question = $state<Question | null>(null);
  showSettings = $state(false);
  /** Testo della ricerca nella lista e posizioni delle solve che la rispettano (`null`: tutte). */
  query = $state("");
  matches = $state<number[] | null>(null);
  /** La media aperta nella finestra "tempi di una media". */
  average = $state<AverageDetail | null>(null);
  /** Algorithm trainer: casi, medie per caso e colori della sessione aperta (`null` altrimenti). */
  training = $state<TrainingInfo | null>(null);
  showCases = $state(false);
  /** Gli obiettivi (letti con "Il tuo spazio" e dopo ogni solve che ne completa uno). */
  goals = $state<GoalView[]>([]);
  showGoals = $state(false);
  showProfile = $state(false);
  /** L'ultima freccia premuta: l'anteprima 3D porta davanti la faccia da quella parte. */
  arrow = $state<{ direction: string; tick: number } | null>(null);
  showSessions = $state(false);
  /** Il benvenuto del primo avvio. */
  welcome = $state(false);
  /** La ricostruzione della solve scelta, e la riproduzione aperta. */
  recon = $state<ReconView | null>(null);
  replay = $state<{ puzzle: string; frames: Preview[]; turns: (Turn | null)[]; moves: string[] } | null>(null);
  /** "Il tuo spazio" (letto quando la scheda si vede). */
  space = $state<Space | null>(null);
  /** I numeri del grafico della sessione aperta (letti quando il grafico si vede). */
  // mai modificato sul posto: senza il controllo profondo il grafico legge i numeri in fretta
  chart = $state.raw<ChartData | null>(null);
  showChart = $state(false);
  /** Le serie accese nel grafico: `single`, `ao5`... */
  chartKinds = $derived.by(() => {
    const saved = this.settings.chart_metrics;
    const kinds = Array.isArray(saved) ? saved.map(String) : [];
    return kinds.length ? kinds : ["single", "ao5", "ao12"];
  });
  /** Gara: il turno in corso, l'evento della finestra di preparazione, il foglio aperto e lo storico. */
  round = $state<RoundView | null>(null);
  roundSetup = $state<string | null>(null);
  roundResult = $state<RoundSummary | null>(null);
  roundHistory = $state<RoundSummary[] | null>(null);
  /** I tempi arrivano da uno Stackmat; stato e livello dell'ingresso audio. */
  stackmatLive = $state(false);
  stackmatStatus = $state<AudioStatus>({ code: "off", detail: "" });
  stackmatLevel = $state(0);
  /** Record fatti con l'ultima solve, mostrati sotto lo scramble; `recordsLeaving` mentre sfumano. */
  records = $state<string[]>([]);
  recordsLeaving = $state(false);

  lang = $derived(String(this.settings.language ?? "en"));
  busy = $derived(this.timerState !== "idle");
  rows = $derived(this.session?.rows ?? []);
  lastRow = $derived(this.rows.length ? this.rows[this.rows.length - 1] : null);
  selectedRow = $derived(this.rows.find((r) => r.id === this.selected) ?? null);
  event = $derived(this.boot?.events.find((e) => e.id === this.session?.info.event) ?? null);
  manual = $derived(this.settings.input_method === "manual");
  /** Modalità concentrazione: restano scramble e tempo, anche a timer fermo. */
  focus = $derived(Boolean(this.settings.focus_mode));
  /** Una finestra è aperta: i tasti non vanno al timer. */
  /** Una finestra della gara è aperta. */
  roundDialog = $derived(this.roundSetup !== null || Boolean(this.round?.pending) || this.roundResult !== null || this.roundHistory !== null);
  modal = $derived(this.menus > 0 || this.showSettings || this.showCases || this.showChart || this.showGoals || this.showProfile || this.showSessions || this.welcome || this.replay !== null || this.question !== null || this.average !== null || this.roundDialog);
  /** Niente cambi di sessione, evento o modalità: il timer è in uso o c'è una gara. */
  locked = $derived(this.busy || this.round !== null);

  t = (key: TextKey, ...values: (string | number)[]) => text(this.lang, key, ...values);

  // -- avvisi e domande --------------------------------------------------------------------------

  #toastTimer = 0;
  /** Mostra un avviso breve; con un'azione resta un po' di più e offre un pulsante. */
  notify(message: string, action?: { label: string; run: () => void }) {
    this.toast = { text: message, action, leaving: false };
    clearTimeout(this.#toastTimer);
    this.#toastTimer = window.setTimeout(() => this.dismissToast(), action ? 6000 : 3200);
  }

  /** Toglie l'avviso: prima sfuma, poi sparisce (durante la solve sparisce subito). */
  dismissToast() {
    clearTimeout(this.#toastTimer);
    if (!this.toast) return;
    const wait = this.busy ? 0 : motionMs(NOTICE_OUT_MS);
    if (!wait) {
      this.toast = null;
      return;
    }
    this.toast.leaving = true;
    this.#toastTimer = window.setTimeout(() => (this.toast = null), wait);
  }

  fail = (error: unknown) => this.notify(String(error));

  /** Mostra una domanda; la risposta è il testo scritto ("" per un semplice sì) o `null`. */
  ask(question: Omit<Question, "resolve">): Promise<string | null> {
    return new Promise((resolve) => {
      this.question = { ...question, resolve };
    });
  }

  answer(value: string | null) {
    const question = this.question;
    this.question = null;
    question?.resolve(value);
  }

  // -- ciò che arriva dal guscio -----------------------------------------------------------------

  /** Lo scramble arrivato prima della risposta di `boot` (al primo avvio non ce n'è uno salvato). */
  #earlyScramble: ScrambleInfo | null = null;
  #ready = false;
  /** Quando è partito lo script della pagina (per la cronologia dell'avvio). */
  #started = 0;

  applyBoot(value: Boot) {
    if (!value.session.scramble.text && this.#earlyScramble) value.session.scramble = this.#earlyScramble;
    this.#earlyScramble = null;
    this.boot = value;
    this.settings = value.settings;
    this.sessions = value.sessions;
    this.session = value.session;
    this.display = value.display;
    this.stackmatLive = value.stackmat_live;
    this.round = value.round;
    this.welcome = value.welcome;
    this.selected = null;
    this.records = [];
    this.chart = null;
    this.refreshRecon();
    this.refreshSearch();
    this.refreshTraining();
    this.refreshChart();
    this.refreshSpace();
    this.refreshImages();
    if (!this.#ready) {
      this.#ready = true;
      // due fotogrammi: il primo con il contenuto è sullo schermo
      requestAnimationFrame(() => requestAnimationFrame(() => this.#reportReady()));
    }
  }

  /** Dice al guscio che il primo contenuto è a schermo (da lì parte il lavoro di fondo). */
  #reportReady() {
    const origin = performance.timeOrigin;
    const paint = performance.getEntriesByName("first-contentful-paint")[0];
    const marks: [string, number][] = [
      ["pagina_origine", origin],
      ["script", origin + this.#started],
      ["contenuto", origin + performance.now()],
    ];
    if (paint) {
      marks.push(["fcp", origin + paint.startTime]);
      api.appReady(marks).catch(() => {});
      return;
    }
    // il primo disegno con contenuto si registra un po' dopo: lo si aspetta al massimo mezzo secondo
    let sent = false;
    const send = (fcp?: PerformanceEntry) => {
      if (sent) return;
      sent = true;
      observer.disconnect();
      if (fcp) marks.push(["fcp", origin + fcp.startTime]);
      api.appReady(marks).catch(() => {});
    };
    const observer = new PerformanceObserver((list) => {
      const entry = list.getEntriesByName("first-contentful-paint")[0];
      if (entry) send(entry);
    });
    observer.observe({ type: "paint", buffered: true });
    setTimeout(() => send(), 500);
  }

  /** Lo scramble che all'avvio mancava: arriva appena generato. */
  #applyScramble = (info: ScrambleInfo) => {
    if (this.session) this.session.scramble = info;
    else this.#earlyScramble = info;
  };

  #showBackground = (dataUrl: string) => {
    if (this.bgImage.startsWith("blob:")) URL.revokeObjectURL(this.bgImage);
    this.bgImage = blobUrl(dataUrl);
  };

  /** Immagine di sfondo e profilo: stanno accanto ai dati, non nelle impostazioni. */
  refreshImages() {
    api
      .backgroundImage()
      .then(this.#showBackground)
      .catch(() => {});
    api
      .profileCard()
      .then((card) => (this.profile = card))
      .catch(() => {});
  }

  applySession = (value: SessionState | null) => {
    if (!value) return;
    this.session = value;
    this.selected = null;
    this.records = [];
    this.chart = null;
    this.refreshRecon();
    this.refreshSearch();
    this.refreshTraining();
    this.refreshChart();
    this.refreshSpace();
    const last = value.rows[value.rows.length - 1];
    this.display = { text: last ? last.time : this.settings.millis ? "0.000" : "0.00", tone: "timer_idle" };
    api.sessionList().then((list) => (this.sessions = list));
  };

  applyPatch = (patch: Patch) => {
    const session = this.session;
    if (!session) return;
    session.rows.splice(patch.from, session.rows.length - patch.from, ...patch.rows);
    session.stats = patch.stats;
    session.summary = patch.summary;
    session.ranks = patch.ranks;
    session.scramble = patch.scramble;
    session.can_undo = patch.can_undo;
    session.can_redo = patch.can_redo;
    session.info.count = patch.count;
    this.display = patch.display;
    if (this.selected && !session.rows.some((r) => r.id === this.selected)) this.select(null);
    const info = this.sessions.find((s) => s.id === session.info.id);
    if (info) info.count = patch.count;
    this.showRecords(patch.records);
    this.refreshRecon();
    this.refreshSearch();
    this.refreshTraining();
    this.refreshChart();
    this.refreshSpace();
  };

  applyTimer(events: TimerOut[]) {
    for (const event of events) {
      if (event.type === "display") this.display = { text: event.text, tone: event.tone };
      else if (event.type === "state") this.timerState = event.state;
      else if (event.type === "alert") this.inspectionAlert(event.seconds);
      else if (event.type === "stackmat_live") {
        this.stackmatLive = event.live;
        this.notify(this.t(event.live ? "stackmatOn" : "stackmatOff"));
      } else if (event.type === "stackmat_lost") this.notify(this.t("stackmatLost"));
      else if (event.type === "stackmat_rejected") this.notify(this.t("stackmatRejected", event.time));
    }
  }

  /** Avviso degli 8 e dei 12 secondi dell'ispezione: a schermo, con un suono o con la voce. */
  inspectionAlert(seconds: number) {
    const mode = this.settings.inspection_alert;
    if (mode === "none") return;
    this.notify(this.t("secondsAlert", seconds));
    if (mode === "beep") beep();
    else if (mode === "voice") say(this.t(seconds === 8 ? "eightSeconds" : "twelveSeconds"), this.lang);
  }

  applyKey = (out: KeyOut) => {
    this.applyTimer(out.events);
    this.round = out.round;
    if (out.patch) {
      this.applyPatch(out.patch);
      this.select(null);
    }
  };

  /** Carica tutto e ascolta il tick del timer; restituisce come smettere. */
  start(): () => void {
    this.#started = performance.now();
    api.boot().then((boot) => this.applyBoot(boot)).catch(this.fail);
    api.stackmatStatus().then((status) => (this.stackmatStatus = status));
    const stops = [
      listen<TimerOut[]>("timer", (event) => this.applyTimer(event.payload)),
      listen<ScrambleInfo>("scramble", (event) => this.#applyScramble(event.payload)),
      // pacchetti dello Stackmat che cambiano qualcosa: tempo, stato, solve registrata
      listen<KeyOut>("stackmat", (event) => this.applyKey(event.payload)),
      listen<AudioStatus>("stackmat_status", (event) => (this.stackmatStatus = event.payload)),
      listen<number>("stackmat_level", (event) => (this.stackmatLevel = event.payload)),
    ];
    return () => {
      for (const stop of stops) stop.then((off) => off());
    };
  }

  // -- timer ---------------------------------------------------------------------------------------

  // I comandi del timer partono uno alla volta, nell'ordine dei tasti: il guscio li esegue su
  // più thread, e un rilascio arrivato prima della sua pressione lascerebbe il timer a metà.
  #timerQueue: Promise<unknown> = Promise.resolve();
  timerCall(call: () => Promise<KeyOut>) {
    this.#timerQueue = this.#timerQueue.then(call).then(this.applyKey).catch(this.fail);
  }

  sendKey(down: boolean, e: KeyboardEvent, space: boolean) {
    // l'istante è quello dell'evento, non quello in cui il comando parte
    const [code, at] = [e.keyCode, e.timeStamp / 1000];
    this.timerCall(() => api.timerKey(down, code, space, at));
  }

  // -- solve ---------------------------------------------------------------------------------------

  select(id: string | null) {
    this.selected = id;
    this.recon = null;
    this.refreshRecon();
  }

  /** La solve mostrata nel dettaglio: quella scelta nella lista, altrimenti l'ultima. */
  detailRow = $derived(this.selectedRow ?? this.lastRow);

  /** Rilegge la ricostruzione della solve del dettaglio. */
  refreshRecon() {
    const id = this.detailRow?.id;
    if (!id) {
      this.recon = null;
      return;
    }
    api
      .reconInfo(id)
      .then((info) => this.detailRow?.id === id && (this.recon = info))
      .catch(this.fail);
  }

  /** Scrive la ricostruzione della solve e la rilegge. */
  saveRecon(row: Row, value: string) {
    if (value.trim() === row.recon) return;
    api
      .setRecon(row.id, value)
      .then((out) => {
        this.applyPatch(out.patch);
        if (this.detailRow?.id === row.id) this.recon = out.info;
      })
      .catch(this.fail);
  }

  /** Apre la riproduzione della ricostruzione. */
  openReplay(row: Row) {
    const info = this.recon;
    if (!info || this.busy) return;
    // i giri servono solo all'animazione: se mancano si salta da uno stato al successivo
    Promise.all([api.reconFrames(row.id), api.reconTurns(row.id).catch(() => [])])
      .then(([frames, turns]) => (this.replay = { puzzle: info.puzzle, frames, turns, moves: info.moves }))
      .catch(this.fail);
  }

  /** Mette o toglie una penalità: un altro clic sullo stesso pulsante la toglie. */
  penalty(row: Row, code: number) {
    api.setPenalty(row.id, row.pen === code ? 0 : code).then(this.applyPatch).catch(this.fail);
  }

  /** Elimina una solve; l'avviso offre subito di annullare. */
  remove(row: Row) {
    api
      .deleteSolve(row.id)
      .then((patch) => {
        this.applyPatch(patch);
        this.notify(this.t("solveDeleted", row.time), { label: this.t("undoShort"), run: this.undo });
      })
      .catch(this.fail);
  }

  /** DNF senza tempo: per quando lo Stackmat non è partito. */
  addDnf() {
    api.addDnf().then(this.applyPatch).catch(this.fail);
  }

  comment(row: Row, value: string) {
    if (value.trim() !== row.comment) api.setComment(row.id, value).then(this.applyPatch).catch(this.fail);
  }

  undo = () => api.undoDelete().then(this.applySession).catch(this.fail);
  redo = () => api.redoDelete().then(this.applySession).catch(this.fail);

  // -- grafico ------------------------------------------------------------------------------------

  /** Rilegge i numeri del grafico, se in questo momento si vede. */
  refreshChart() {
    if (this.settings.chart_show === false && !this.showChart) return;
    const kinds = ((this.settings.stats_averages as number[]) ?? []).map((n) => `ao${n}`);
    api
      .chartData(kinds)
      .then((data) => (this.chart = data))
      .catch(this.fail);
  }

  openTab(tab: "stats" | "space") {
    this.tab = tab;
    this.refreshSpace();
  }

  /** Rilegge "Il tuo spazio", se la scheda si vede. */
  refreshSpace() {
    if (this.tab !== "space" && !this.showGoals) return;
    api
      .space()
      .then((space) => (this.space = space))
      .catch(this.fail);
    api
      .goals()
      .then((goals) => (this.goals = goals))
      .catch(this.fail);
  }

  // -- obiettivi -----------------------------------------------------------------------------------

  openGoals() {
    if (this.busy) return;
    this.showGoals = true;
    this.refreshSpace();
  }

  addGoal = (form: GoalForm) => api.addGoal(form).then((goals) => (this.goals = goals));

  async goalAction(action: "done" | "archive" | "restart" | "delete", goal: GoalView) {
    if (action === "delete") {
      const yes = await this.ask({ title: this.t("goalDelete"), text: goal.title, confirm: this.t("delete"), danger: true });
      if (yes === null) return;
    }
    const call = { done: () => api.setGoalDone(goal.id, true), archive: () => api.archiveGoal(goal.id), restart: () => api.restartGoal(goal.id), delete: () => api.deleteGoal(goal.id) }[action];
    call()
      .then((goals) => (this.goals = goals))
      .catch(this.fail);
  }

  openChart() {
    if (this.busy) return;
    this.showChart = true;
    this.refreshChart();
  }

  // -- gara ---------------------------------------------------------------------------------------

  /** Il testo del tempo a riposo fuori dalla gara: l'ultima solve, o lo zero. */
  #idleDisplay(): Display {
    return { text: this.lastRow ? this.lastRow.time : this.settings.millis ? "0.000" : "0.00", tone: "timer_idle" };
  }

  openRoundSetup() {
    if (!this.locked && this.session) this.roundSetup = this.session.info.event;
  }

  #setRound = (view: RoundView) => (this.round = view);

  roundManual = (text: string) => api.roundManual(text).then(this.#setRound);
  roundDnf = () => api.roundDnf().then(this.#setRound).catch(this.fail);
  roundPenalty = (code: number) => api.roundPenalty(code).then(this.#setRound).catch(this.fail);

  roundConfirm() {
    api
      .roundConfirm()
      .then((step) => {
        this.round = step.round;
        if (step.round) {
          const last = step.round.results.at(-1);
          if (last) this.display = { text: last, tone: "timer_idle" };
        } else {
          this.display = this.#idleDisplay();
        }
        if (step.result) this.roundResult = step.result;
      })
      .catch(this.fail);
  }

  async roundExtra() {
    const round = this.round;
    if (!round || this.busy) return;
    const yes = await this.ask({ title: this.t("roundExtraTitle"), text: this.t("roundExtraAsk", round.extras_left), confirm: this.t("roundExtraDo") });
    if (yes !== null) api.roundExtra().then(this.#setRound).catch(this.fail);
  }

  async cancelRound() {
    if (!this.round) return;
    const yes = await this.ask({ title: this.t("roundQuit"), text: this.t("roundQuitAsk"), confirm: this.t("roundQuitDo"), danger: true });
    if (yes === null) return;
    api
      .cancelRound()
      .then(() => {
        this.round = null;
        this.timerState = "idle";
        this.display = this.#idleDisplay();
      })
      .catch(this.fail);
  }

  openRoundHistory() {
    api
      .roundHistory()
      .then((list) => {
        this.roundHistory = list;
        this.roundSetup = null;
      })
      .catch(this.fail);
  }

  async deleteRound(round: RoundSummary) {
    const yes = await this.ask({ title: this.t("roundDelete"), text: this.t("roundDeleteAsk", round.name, round.round_name), confirm: this.t("delete"), danger: true });
    if (yes !== null) api.deleteRound(round.id).then((list) => (this.roundHistory = list)).catch(this.fail);
  }

  // -- Algorithm trainer --------------------------------------------------------------------------

  /** Rilegge casi e medie per caso: dopo ogni modifica alla sessione di allenamento. */
  refreshTraining() {
    if (this.session?.info.kind !== "training") {
      this.training = null;
      return;
    }
    api
      .trainingInfo()
      .then((info) => (this.training = info))
      .catch(this.fail);
  }

  setTrainingCases(cases: string[]) {
    api.setTrainingCases(cases).then(this.applySession).catch(this.fail);
  }

  /** Ordine dei casi o colori con cui si tiene il cubo: poi si rileggono casi e scramble. */
  setTrainingSetting(key: string, value: string) {
    api
      .setSetting(key, value)
      .then((out) => {
        this.settings = out.settings;
        if (out.session && this.session) this.session.scramble = out.session.scramble;
        this.refreshTraining();
      })
      .catch(this.fail);
  }

  // -- ricerca, medie, record --------------------------------------------------------------------

  #searchRun = 0;
  /** Rifà la ricerca: dopo ogni modifica alle solve e quando cambia il testo. */
  refreshSearch() {
    const run = ++this.#searchRun;
    if (!this.query.trim()) {
      this.matches = null;
      return;
    }
    api
      .searchSolves(this.query)
      .then((found) => run === this.#searchRun && (this.matches = found))
      .catch(this.fail);
  }

  setQuery(text: string) {
    this.query = text;
    this.refreshSearch();
  }

  /** Apre i tempi della media `kind` che finisce alla solve in posizione `end`. */
  openAverage(kind: string, end: number) {
    if (this.busy) return;
    if (kind === "single") {
      const row = this.rows[end];
      if (row) this.select(row.id);
      return;
    }
    api
      .averageAt(kind, end)
      .then((detail) => (this.average = detail))
      .catch(this.fail);
  }

  #recordsTimer = 0;
  /** Mostra i record appena fatti sotto lo scramble; con una lista vuota toglie quelli che ci sono. */
  showRecords(lines: string[]) {
    if (!lines.length) {
      this.hideRecords();
      return;
    }
    clearTimeout(this.#recordsTimer);
    this.records = lines;
    this.recordsLeaving = false;
    const seconds = Number(this.settings.notification_seconds ?? 5);
    this.#recordsTimer = window.setTimeout(() => this.hideRecords(), Math.max(1, seconds) * 1000);
  }

  /** Toglie i record: prima sfumano, poi spariscono. Durante la solve spariscono subito
   *  (niente si muove tra la pressione della barra e la fine della solve). */
  hideRecords() {
    clearTimeout(this.#recordsTimer);
    if (!this.records.length) return;
    const clear = () => {
      this.records = [];
      this.recordsLeaving = false;
    };
    const wait = this.busy ? 0 : motionMs(NOTICE_OUT_MS);
    if (!wait) return clear();
    this.recordsLeaving = true;
    this.#recordsTimer = window.setTimeout(clear, wait);
  }

  // -- scramble ------------------------------------------------------------------------------------

  scramble(next: boolean) {
    (next ? api.nextScramble() : api.previousScramble()).then((info) => this.session && (this.session.scramble = info)).catch(this.fail);
  }

  copyScramble(value = this.session?.scramble.text ?? "") {
    if (value) navigator.clipboard.writeText(value).then(() => this.notify(this.t("copied")));
  }

  /** Clic sullo scramble: copia, passa al prossimo o niente, secondo le impostazioni. */
  scrambleClick(value: string) {
    const action = this.settings.scramble_click ?? "copy";
    if (action === "next" && !this.round) this.scramble(true);
    else if (action !== "none") this.copyScramble(value);
  }

  // -- sessioni ------------------------------------------------------------------------------------

  selectEvent = (event: string) => api.selectEvent(event).then(this.applySession).catch(this.fail);
  selectSession = (id: string) => api.selectSession(id).then(this.applySession).catch(this.fail);
  newSession = () => api.newSession(null, null).then(this.applySession).catch(this.fail);
  openTraining = (set: string) => api.openTraining(set).then(this.applySession).catch(this.fail);

  /** Rinomina una sessione (quella aperta, se non ne viene indicata un'altra). */
  async renameSession(target?: SessionInfo) {
    const info = target ?? this.session?.info;
    if (!info) return;
    const name = await this.ask({ title: this.t("renameSession"), input: info.name, confirm: this.t("rename") });
    if (!name?.trim()) return;
    api
      .renameSession(info.id, name)
      .then((list) => {
        this.sessions = list;
        if (this.session?.info.id === info.id) this.session.info.name = name.trim();
      })
      .catch(this.fail);
  }

  /** Sposta una sessione di un posto nell'elenco. */
  moveSession(id: string, step: number) {
    const ids = this.sessions.map((s) => s.id);
    const at = ids.indexOf(id);
    const to = at + step;
    if (at < 0 || to < 0 || to >= ids.length) return;
    [ids[at], ids[to]] = [ids[to], ids[at]];
    api
      .reorderSessions(ids)
      .then((list) => (this.sessions = list))
      .catch(this.fail);
  }

  /** Toglie o aggiunge una media alla tabella delle statistiche. */
  setAverage(n: number, on: boolean) {
    const now = ((this.settings.stats_averages as number[]) ?? []).filter((x) => x !== n);
    this.setSetting("stats_averages", on ? [...now, n] : now);
  }

  async addAverage() {
    const value = await this.ask({ title: this.t("averageAdd"), text: this.t("averageAddHint"), input: "", confirm: this.t("averageAddDo") });
    const n = Number(value);
    if (value !== null && Number.isInteger(n) && n >= 3) this.setAverage(n, true);
    else if (value !== null) this.notify(this.t("averageAddBad"));
  }

  /** Elimina una sessione (quella aperta, se non ne viene indicata un'altra), dopo una conferma. */
  async deleteSession(target?: SessionInfo) {
    const info = target ?? this.session?.info;
    if (!info) return;
    const yes = await this.ask({
      title: this.t("deleteSession"),
      text: this.t("deleteSessionAsk", info.name, info.count),
      confirm: this.t("delete"),
      danger: true,
    });
    if (yes !== null) api.deleteSession(info.id).then(this.applySession).catch(this.fail);
  }

  // -- impostazioni e dati -------------------------------------------------------------------------

  setSetting = (key: string, value: unknown) => this.setSettings([[key, value]]);

  /** Una o più impostazioni insieme (un tema, il ripristino di una pagina): in ordine, un solo ridisegno. */
  async setSettings(pairs: [string, unknown][]) {
    if (!pairs.length) return;
    try {
      let out = await api.setSetting(...pairs[0]);
      for (const pair of pairs.slice(1)) out = await api.setSetting(...pair);
      this.settings = out.settings;
      const keep = this.selected;
      this.applySession(out.session);
      this.selected = keep;
      this.refreshRecon();
      this.refreshChart();
      this.refreshSpace();
    } catch (error) {
      this.fail(error);
    }
  }

  /** Cambia l'immagine di sfondo (data URL); vuoto la toglie. */
  setBackground(dataUrl: string) {
    api
      .setBackgroundImage(dataUrl)
      .then(this.#showBackground)
      .catch(this.fail);
  }

  saveProfile(name: string, bio: string) {
    api
      .setProfileCard(name, bio)
      .then((card) => (this.profile = card))
      .catch(this.fail);
  }

  /** Cambia l'immagine del profilo (data URL); vuoto la toglie. */
  setProfileImage(dataUrl: string) {
    api
      .setProfileImage(dataUrl)
      .then((card) => (this.profile = card))
      .catch(this.fail);
  }

  toggleFocus() {
    if (this.busy) return;
    const on = !this.focus;
    this.setSetting("focus_mode", on);
    if (on) this.notify(this.t("focusOn"));
  }

  importLegacy() {
    api
      .importLegacy()
      .then((out) => {
        this.applyBoot(out.boot);
        this.notify(this.t("imported", out.sessions, out.solves) + this.leftOut(out.left_out));
      })
      .catch(this.fail);
  }

  async resetSettings() {
    const yes = await this.ask({ title: this.t("resetAll"), text: this.t("resetAsk"), confirm: this.t("resetAll"), danger: true });
    if (yes === null) return;
    api
      .resetSettings()
      .then((out) => {
        this.settings = out.settings;
        this.applySession(out.session);
        this.refreshImages();
      })
      .catch(this.fail);
  }

  /** Chiude il benvenuto: non torna più. */
  closeWelcome() {
    this.welcome = false;
    this.setSetting("onboarding_done", true);
  }

  exportBackup() {
    api
      .exportBackup()
      .then(async (path) => {
        const out = await api.backupLeftOut().catch(() => [] as string[]);
        this.notify(this.t("savedTo", path) + this.leftOut(out));
      })
      .catch(this.fail);
  }

  /** Le immagini rimaste fuori da un backup o da un import, in coda all'avviso. */
  leftOut(list: string[]): string {
    return list.length ? " · " + this.t("leftOut", list.join(", ")) : "";
  }

  /** Rimette i dati di un backup (il testo del file scelto), dopo una conferma. */
  async restoreBackup(text: string) {
    const yes = await this.ask({ title: this.t("backupRestore"), text: this.t("backupRestoreAsk"), confirm: this.t("backupRestoreDo"), danger: true });
    if (yes === null) return;
    api
      .restoreBackup(text)
      .then((out) => {
        this.applyBoot(out.boot);
        this.notify(this.t("backupRestored", out.sessions, out.solves) + this.leftOut(out.left_out));
      })
      .catch(this.fail);
  }

  /** Importa un export di csTimer (il testo del file scelto). */
  importCstimer(text: string) {
    api
      .importCstimer(text)
      .then((out) => {
        this.applyBoot(out.boot);
        const skipped = out.skipped.length ? " · " + this.t("cstimerSkipped", out.skipped.join(", ")) : "";
        this.notify(out.sessions ? this.t("imported", out.sessions, out.solves) + skipped : this.t("cstimerNothing") + skipped);
      })
      .catch(() => this.notify(this.t("cstimerBad")));
  }

  skipLegacy() {
    api.dismissLegacy().then(() => this.boot && (this.boot.legacy = null));
  }
}

export const app = new App();

// in sviluppo lo stato è raggiungibile dalla console (e da tools/guarda_app.mjs)
if (import.meta.env.DEV) (window as unknown as { app: App }).app = app;
