// Comandi del guscio Rust e tipi di ciò che restituiscono (vedi src-tauri/src/core.rs).
// L'interfaccia non fa conti: mostra testi già pronti.
import { invoke } from "@tauri-apps/api/core";
import type { Preview } from "./puzzle";

export type EventInfo = {
  id: string;
  name: string;
  short: string;
  puzzle: string;
  wca: boolean;
  blind: boolean;
  hint: string;
  training: string[];
};

export type SessionInfo = { id: string; name: string; event: string; kind: "normal" | "training"; count: number };

export type Row = {
  id: string;
  time: string;
  raw: string;
  pen: number;
  date: number;
  ao5: string;
  ao12: string;
  scramble: string;
  comment: string;
  case: string;
  case_label: string;
  recon: string;
  pb: boolean;
  pb5: boolean;
  pb12: boolean;
};

/** Posti in classifica (1 = PB): coppie (posizione della solve, posto) per statistica. */
export type Ranks = { single: [number, number][]; ao5: [number, number][]; ao12: [number, number][] };

export type AverageRow = { index: number; id: string; time: string; scramble: string; excluded: boolean; tag: "best" | "worst" | "" };
export type AverageDetail = {
  kind: string;
  value: string;
  first: number;
  last: number;
  trimmed: number;
  best: string;
  worst: string;
  sigma: string;
  rows: AverageRow[];
  text: string;
};

/** I numeri del grafico: tempi in millisecondi, `null` dove non c'è un valore. */
export type ChartData = { single: (number | null)[]; averages: [string, (number | null)[]][]; dnf: number[]; pb: number[]; dates: number[] };

/** "Il tuo spazio": streak, giornata rispetto al solito, attività. */
export type Space = {
  streak: { length: number; active: boolean; color: string; longest: number };
  improvement: { reference: string; today: string; usual: string; delta: string; faster: boolean | null; today_count: number; usual_count: number; usual_day: string };
  activity: { date: string; count: number; future: boolean }[];
  busiest: number;
  today_count: number;
};

/** Un obiettivo come si mostra. `place`: in corso, scaduto ancora al suo posto, in archivio. */
export type GoalView = {
  id: string;
  title: string;
  scope: string;
  place: "active" | "missed" | "archive";
  done: boolean;
  measurable: boolean;
  countdown: string;
  deadline: number;
  fraction: number | null;
  progress: string;
  archive: string;
};
/** Quello che si sceglie creando un obiettivo. */
export type GoalForm = {
  kind: string;
  text: string;
  event: string;
  session_only: boolean;
  period: string;
  days_long: number;
  metric: string;
  target: string;
  count: number;
  days: number;
  consecutive: boolean;
  pct: number;
};

/** Le statistiche di un gruppo di solve, già scritte. */
export type DescribeView = {
  n: number;
  dnf: number;
  plus2: number;
  success: string;
  mean: string;
  median: string;
  best: string;
  worst: string;
  sd: string;
  consistency: string;
  time: string;
  subx: [string, number][];
};
export type ProfileQuery = { event: string; period: string; start: string; group: string };
/** Tutto ciò che mostra il Profilo (vedi src-tauri/src/core/profile.rs). */
export type ProfileData = {
  events: { id: string; name: string; count: number }[];
  event: string;
  overall: DescribeView;
  report: {
    kind: string;
    label: string;
    prev_label: string;
    start: string;
    prev_start: string;
    next_start: string;
    n: number;
    prev_n: number;
    time: string;
    prev_time: string;
    days_active: number;
    sessions: number;
    streak: number;
    is_current: boolean;
    in_future: boolean;
    activity_labels: string[];
    activity: number[];
    busiest_day: [string, number] | null;
    events: {
      id: string;
      name: string;
      n: number;
      prev_n: number;
      stats: DescribeView;
      vs_usual: string;
      faster: boolean | null;
      steadier: string;
      usual_mean: string;
      pbs: { kind: string; value: string; date: number }[];
      best_avgs: [string, string][];
    }[];
  };
  insights: { family: string; title: string; tone: string; text: string }[];
  records: { kind: string; value: string; date: number; previous: string; history: [string, number, string][] }[];
  group: string;
  trend: { label: string; n: number; dnf: number; mean: string; mean_ms: number | null; median: string; best: string; sd: string; time: string }[];
  chart: ChartData;
  activity: {
    days: [string, number, boolean][];
    busiest: number;
    weekdays: number[];
    hours: number[];
    total: number;
    time: string;
    days_active: number;
    first_day: string;
    streak: number;
    longest: number;
  };
};

/** Quello che si ricava dalla ricostruzione di una solve. */
export type ReconView = {
  available: boolean;
  text: string;
  stm: number;
  tps: string;
  lines: [string, number][];
  solved: boolean;
  error: string;
  moves: string[];
  puzzle: string;
};

export type StatRow = { kind: string; current: string; best: string; best_at: number | null };
export type Summary = { count: number; solved: number; mean: string };
export type ScrambleInfo = {
  text: string;
  case: string;
  case_name: string;
  /** Disegno del caso e come impaginarlo (vedi CaseIcon). */
  case_cells: string;
  case_view: string;
  case_size: number;
  case_rings: number;
  /** Nell'allenamento: le facce del cubo che colorano le facce del modello; vuoto altrimenti. */
  faces: string;
  has_previous: boolean;
};

export type CaseItem = {
  id: string;
  name: string;
  label: string;
  alg: string;
  cells: string;
  selected: boolean;
  count: number;
  dnf: number;
  mean: string;
  delta: string;
};
export type CaseExtreme = { name: string; mean: string; delta: string };
export type TrainingInfo = {
  set: string;
  set_name: string;
  view: string;
  size: number;
  rings: number;
  top: string;
  front: string;
  fronts: string[];
  faces: string;
  pick: string;
  groups: { name: string; subs: { name: string; cases: CaseItem[] }[] }[];
  selected: number;
  total: number;
  baseline: string;
  measured: number;
  fastest: CaseExtreme | null;
  slowest: CaseExtreme | null;
};
export type Display = { text: string; tone: string };

export type SessionState = {
  info: SessionInfo;
  rows: Row[];
  stats: StatRow[];
  summary: Summary;
  ranks: Ranks;
  scramble: ScrambleInfo;
  can_undo: boolean;
  can_redo: boolean;
};

export type Patch = {
  from: number;
  rows: Row[];
  count: number;
  stats: StatRow[];
  summary: Summary;
  ranks: Ranks;
  scramble: ScrambleInfo;
  can_undo: boolean;
  can_redo: boolean;
  display: Display;
  records: string[];
};

export type TimerOut =
  | { type: "display"; text: string; tone: string }
  | { type: "state"; state: string }
  | { type: "started" }
  | { type: "alert"; seconds: number }
  | { type: "inspection_done"; penalty: number }
  | { type: "stackmat_lost" }
  | { type: "stackmat_rejected"; time: string }
  | { type: "stackmat_live"; live: boolean };

export type KeyOut = { handled: boolean; events: TimerOut[]; patch: Patch | null; round: RoundView | null };

/** Il tentativo di gara da confermare. */
export type PendingAttempt = { time: string; raw: string; pen: number; over_limit: boolean };
/** Il turno di gara in corso. */
export type RoundView = {
  event: string;
  event_name: string;
  puzzle: string;
  format: "ao5" | "bo3";
  name: string;
  round_name: string;
  label: string;
  total: number;
  cutoff: string;
  limit: string;
  results: string[];
  scramble: string;
  extras_left: number;
  bpa: string;
  wpa: string;
  needed: { kind: "impossible" | "anything" | "below"; target: string; time: string } | null;
  pending: PendingAttempt | null;
};
export type RoundDefaults = { event: string; format: "ao5" | "bo3"; cutoff: string; limit: string; cutoff_attempts: number; target_hint: string };
export type RoundSetup = { event: string; cutoff: string; limit: string; name: string; round_name: string; competitor: string; group: string; competitor_id: string; target: string };
/** Un turno giocato, con il foglio. */
export type RoundSummary = {
  id: string;
  date: number;
  event: string;
  event_name: string;
  format: "ao5" | "bo3";
  total: number;
  name: string;
  round_name: string;
  competitor: string;
  group: string;
  competitor_id: string;
  cutoff: string;
  limit: string;
  attempts: { label: string; result: string; scramble: string; trimmed: boolean }[];
  best: string;
  average: string;
  made_cutoff: boolean;
  line: string;
};
export type Settings = Record<string, unknown>;
export type LegacyFound = { sessions: number; solves: number };

export type Boot = {
  name: string;
  version: string;
  settings: Settings;
  events: EventInfo[];
  sessions: SessionInfo[];
  session: SessionState;
  display: Display;
  legacy: LegacyFound | null;
  stackmat_live: boolean;
  round: RoundView | null;
  welcome: boolean;
};

/** Stato dell'ascolto dello Stackmat: `off`, `nodevice`, `nosignal`, `ok`, `error`. */
export type AudioStatus = { code: string; detail: string };

/** Secondi dell'orologio dell'interfaccia: lo stesso degli istanti degli eventi della tastiera. */
export const now = () => performance.now() / 1000;

export const api = {
  boot: () => invoke<Boot>("boot", { now: now(), locale: navigator.language || "en" }),
  timerKey: (down: boolean, key: number, space: boolean, t: number) => invoke<KeyOut>("timer_key", { down, key, space, t }),
  timerCancel: () => invoke<KeyOut>("timer_cancel"),
  timerBlur: () => invoke<KeyOut>("timer_blur"),
  manualEntry: (text: string) => invoke<Patch>("manual_entry", { text }),
  setPenalty: (id: string, penalty: number) => invoke<Patch>("set_penalty", { id, penalty }),
  setComment: (id: string, comment: string) => invoke<Patch>("set_comment", { id, comment }),
  deleteSolve: (id: string) => invoke<Patch>("delete_solve", { id }),
  undoDelete: () => invoke<SessionState | null>("undo_delete"),
  redoDelete: () => invoke<SessionState | null>("redo_delete"),
  nextScramble: () => invoke<ScrambleInfo>("next_scramble"),
  previousScramble: () => invoke<ScrambleInfo>("previous_scramble"),
  sessionList: () => invoke<SessionInfo[]>("session_list"),
  selectSession: (id: string) => invoke<SessionState>("select_session", { id }),
  selectEvent: (event: string) => invoke<SessionState>("select_event", { event }),
  newSession: (event: string | null, name: string | null) => invoke<SessionState>("new_session", { event, name }),
  openTraining: (set: string) => invoke<SessionState>("open_training", { set }),
  renameSession: (id: string, name: string) => invoke<SessionInfo[]>("rename_session", { id, name }),
  deleteSession: (id: string) => invoke<SessionState>("delete_session", { id }),
  setSetting: (key: string, value: unknown) => invoke<{ settings: Settings; session: SessionState | null }>("set_setting", { key, value }),
  importLegacy: () => invoke<{ sessions: number; solves: number; boot: Boot }>("import_legacy"),
  dismissLegacy: () => invoke<void>("dismiss_legacy"),
  searchSolves: (text: string) => invoke<number[] | null>("search_solves", { text }),
  averageAt: (kind: string, end: number) => invoke<AverageDetail>("average_at", { kind, end }),
  trainingInfo: () => invoke<TrainingInfo | null>("training_info"),
  addDnf: () => invoke<Patch>("add_dnf"),
  reorderSessions: (ids: string[]) => invoke<SessionInfo[]>("reorder_sessions", { ids }),
  resetSettings: () => invoke<{ settings: Settings; session: SessionState | null }>("reset_settings"),
  exportBackup: () => invoke<string>("export_backup"),
  restoreBackup: (text: string) =>
    invoke<{ sessions: number; solves: number; goals: number; rounds: number; settings: boolean; safety_copy: string; boot: Boot }>("restore_backup", { text }),
  reconInfo: (id: string) => invoke<ReconView>("recon_info", { id }),
  setRecon: (id: string, text: string) => invoke<{ patch: Patch; info: ReconView }>("set_recon", { id, text }),
  reconFrames: (id: string) => invoke<Preview[]>("recon_frames", { id }),
  profile: (query: ProfileQuery) => invoke<ProfileData>("profile", { query }),
  profileCompare: (event: string, a: [string, string], b: [string, string]) => invoke<[DescribeView, DescribeView]>("profile_compare", { event, a, b }),
  goals: () => invoke<GoalView[]>("goals"),
  addGoal: (form: GoalForm) => invoke<GoalView[]>("add_goal", { form }),
  setGoalDone: (id: string, done: boolean) => invoke<GoalView[]>("set_goal_done", { id, done }),
  archiveGoal: (id: string) => invoke<GoalView[]>("archive_goal", { id }),
  restartGoal: (id: string) => invoke<GoalView[]>("restart_goal", { id }),
  deleteGoal: (id: string) => invoke<GoalView[]>("delete_goal", { id }),
  importCstimer: (text: string) => invoke<{ sessions: number; solves: number; skipped: string[]; boot: Boot }>("import_cstimer", { text }),
  space: () => invoke<Space>("space"),
  chartData: (kinds: string[]) => invoke<ChartData>("chart_data", { kinds }),
  roundDefaults: (event: string) => invoke<RoundDefaults>("round_defaults", { event }),
  startRound: (setup: RoundSetup) => invoke<RoundView>("start_round", { setup }),
  roundManual: (text: string) => invoke<RoundView>("round_manual", { text }),
  roundDnf: () => invoke<RoundView>("round_dnf"),
  roundPenalty: (penalty: number) => invoke<RoundView>("round_penalty", { penalty }),
  roundConfirm: () => invoke<{ round: RoundView | null; result: RoundSummary | null }>("round_confirm"),
  roundExtra: () => invoke<RoundView>("round_extra"),
  cancelRound: () => invoke<void>("cancel_round"),
  roundHistory: () => invoke<RoundSummary[]>("round_history"),
  deleteRound: (id: string) => invoke<RoundSummary[]>("delete_round", { id }),
  saveDownload: (name: string, bytes: Uint8Array) => invoke<string>("save_download", { name, bytes: Array.from(bytes) }),
  stackmatStatus: () => invoke<AudioStatus>("stackmat_status"),
  audioDevices: () => invoke<string[]>("audio_devices"),
  setTrainingCases: (cases: string[]) => invoke<SessionState>("set_training_cases", { cases }),
};
