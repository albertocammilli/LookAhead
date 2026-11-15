// Comandi del guscio Rust e tipi di ciò che restituiscono (vedi src-tauri/src/core.rs).
// L'interfaccia non fa conti: mostra testi già pronti.
import { invoke } from "@tauri-apps/api/core";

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
  recon: string;
  pb: boolean;
};

export type StatRow = { kind: string; current: string; best: string; best_at: number | null };
export type Summary = { count: number; solved: number; mean: string };
export type ScrambleInfo = { text: string; case: string; case_name: string; has_previous: boolean };
export type Display = { text: string; tone: string };

export type SessionState = {
  info: SessionInfo;
  rows: Row[];
  stats: StatRow[];
  summary: Summary;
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
  scramble: ScrambleInfo;
  can_undo: boolean;
  can_redo: boolean;
  display: Display;
};

export type TimerOut =
  | { type: "display"; text: string; tone: string }
  | { type: "state"; state: string }
  | { type: "started" }
  | { type: "alert"; seconds: number }
  | { type: "inspection_done"; penalty: number }
  | { type: "stackmat_lost" }
  | { type: "stackmat_rejected"; time: string };

export type KeyOut = { handled: boolean; events: TimerOut[]; patch: Patch | null };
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
};

/** Secondi dell'orologio dell'interfaccia: lo stesso degli istanti degli eventi della tastiera. */
export const now = () => performance.now() / 1000;

export const api = {
  boot: () => invoke<Boot>("boot", { now: now() }),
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
  setSetting: (key: string, value: unknown) => invoke<{ settings: Settings; session: SessionState }>("set_setting", { key, value }),
  importLegacy: () => invoke<{ sessions: number; solves: number; boot: Boot }>("import_legacy"),
  dismissLegacy: () => invoke<void>("dismiss_legacy"),
};
