//! La finestra delle impostazioni (`SettingsDialog.svelte` dell'app Tauri): le stesse pagine,
//! le stesse voci e gli stessi testi (`crate::i18n`, generato da `i18n.ts`). Ogni modifica vale
//! subito ([`App::imposta`]); la finestra si ridisegna da [`App::impostazioni`].
//!
//! Le voci sono una tabella (chiave, etichetta, tipo), così la ricerca le trova tutte. Le righe
//! già mostrate si aggiornano sul posto (`set_row_data` solo dove qualcosa è cambiato): un campo
//! con il fuoco o il cursore che si trascina non si perdono a ogni modifica.

use std::path::PathBuf;
use std::rc::Rc;

use base64::Engine;
use la_core::model::Lang;
use la_core::settings::Settings;
use serde_json::{Map, Value};
use slint::{ComponentHandle, Image, Model, ModelRc, Rgba8Pixel, SharedPixelBuffer, VecModel};

use super::{App, Attesa, sull_app};
use crate::i18n::{tr, trf};
use crate::{ColoreImp, Domanda, Imp, PaginaImp, RigaColori, RigaVoci, Stile, TemaImp, Voce, VoceImp, sistema, tema, testi};

fn testi_profilo(core: &la_app::core::Core) -> (String, String) {
    core.profile_card().map(|c| (c.name, c.bio)).unwrap_or_default()
}

// -- la tabella delle voci -----------------------------------------------------------------------

/// Una scelta: il valore (come testo) e il nome (chiave dei testi, o un testo uguale in ogni
/// lingua come "12.34").
type Opzione = (&'static str, &'static str);

#[derive(Clone, Copy)]
enum Tipo {
    Bool,
    Select(&'static [Opzione]),
    Segment(&'static [Opzione]),
    Number { min: f64, max: f64, passo: f64, unita: &'static str },
    Range { min: f64, max: f64, passo: f64, unita: &'static str },
    /// Frecce di `passo` in `passo` e un campo dove si scrive un intero qualsiasi tra `min` e `max`.
    Passi { min: f64, max: f64, passo: f64, unita: &'static str },
    List,
    Kinds,
    Font(&'static [&'static str]),
    Colors { gruppo: &'static str, colori: &'static [Opzione] },
    /// Controlli fatti apposta: tema, dispositivo e livello dello Stackmat, riquadri dello
    /// spazio, immagine di sfondo, backup, csTimer, informazioni.
    Speciale(&'static str),
}

struct VoceT {
    scheda: u8,
    sottogruppo: &'static str,
    chiave: &'static str,
    etichetta: &'static str,
    aiuto: &'static str,
    tipo: Tipo,
}

struct PaginaT {
    id: &'static str,
    icona: &'static str,
    titolo: &'static str,
    descrizione: &'static str,
    voci: &'static [VoceT],
}

struct GruppoT {
    titolo: &'static str,
    pagine: &'static [PaginaT],
}

const fn v(chiave: &'static str, etichetta: &'static str, tipo: Tipo) -> VoceT {
    VoceT { scheda: 0, sottogruppo: "", chiave, etichetta, aiuto: "", tipo }
}

const fn va(chiave: &'static str, etichetta: &'static str, aiuto: &'static str, tipo: Tipo) -> VoceT {
    VoceT { scheda: 0, sottogruppo: "", chiave, etichetta, aiuto, tipo }
}

const fn vg(sottogruppo: &'static str, chiave: &'static str, etichetta: &'static str, tipo: Tipo) -> VoceT {
    VoceT { scheda: 0, sottogruppo, chiave, etichetta, aiuto: "", tipo }
}

const fn vag(sottogruppo: &'static str, chiave: &'static str, etichetta: &'static str, aiuto: &'static str, tipo: Tipo) -> VoceT {
    VoceT { scheda: 0, sottogruppo, chiave, etichetta, aiuto, tipo }
}

const fn v_s(scheda: u8, chiave: &'static str, etichetta: &'static str, tipo: Tipo) -> VoceT {
    VoceT { scheda, sottogruppo: "", chiave, etichetta, aiuto: "", tipo }
}

const fn vg_s(scheda: u8, sottogruppo: &'static str, chiave: &'static str, etichetta: &'static str, tipo: Tipo) -> VoceT {
    VoceT { scheda, sottogruppo, chiave, etichetta, aiuto: "", tipo }
}

const UI_FONTS: &[&str] = &["Manrope", "Segoe UI", "Bahnschrift", "Calibri", "Arial", "Verdana", "Tahoma"];
const TIMER_FONTS: &[&str] = &["Segoe UI Variable Display", "Segoe UI", "Bahnschrift", "Cascadia Mono", "Consolas", "Arial", "Impact"];
const MONO_FONTS: &[&str] = &["Cascadia Mono", "Cascadia Code", "Consolas", "Courier New", "Lucida Console", "Segoe UI"];

/// I riquadri di "Il tuo spazio" che si possono mostrare.
const WIDGETS: &[Opzione] = &[("streak", "streakTitle"), ("improvement", "usual"), ("activity", "activity"), ("goal", "goals")];

/// I temi nell'ordine di `THEME_ORDER`.
const TEMI: &[&str] = &["dark", "graphite", "midnight", "light", "cstimer"];

/// I puzzle selezionabili nel selettore dei colori.
const PUZZLE_COLORI: &[Opzione] = &[
    ("cube", "pzCube"),
    ("skewb", "pzSkewb"),
    ("pyra", "pzPyra"),
    ("minx", "pzMinx"),
    ("fto", "nativePzFto"),
    ("sq1", "nativePzSq1"),
    ("other", "pzOther"),
];

const GRUPPI: &[GruppoT] = &[
    GruppoT {
        titolo: "nativeGroupPersonal",
        pagine: &[
            PaginaT {
                id: "account",
                icona: "user",
                titolo: "nativeAccount",
                descrizione: "nativeAccountDesc",
                voci: &[v("account", "nativeAccount", Tipo::Speciale("account"))],
            },
            PaginaT {
                id: "profile",
                icona: "medal",
                titolo: "profile",
                descrizione: "nativeProfileDesc",
                voci: &[
                    vag("nativeSgProfileIdentity", "profile_photo", "nativeProfilePhoto", "nativeProfilePhotoHint", Tipo::Speciale("profile_photo")),
                    vg("nativeSgProfileIdentity", "profile_name", "nativeProfileName", Tipo::Speciale("profile_text")),
                    vg("nativeSgProfileIdentity", "profile_bio", "nativeProfileBio", Tipo::Speciale("profile_text")),
                    vg("nativeSgProfileIdentity", "profile_wca", "nativeProfileWca", Tipo::Speciale("profile_text")),
                    vg("nativeSgProfileShowcase", "profile_main_event", "nativeProfileMainEvent", Tipo::Speciale("profile_event")),
                    vg("nativeSgProfileShowcase", "profile_main_cube", "nativeProfileMainCube", Tipo::Speciale("profile_text")),
                    vg("nativeSgProfileShowcase", "profile_showcase_icons", "nativeProfileIcons", Tipo::Speciale("profile_icons")),
                ],
            },
        ],
    },
    GruppoT {
        titolo: "nativeGroupSolving",
        pagine: &[
            PaginaT {
                id: "timer",
                icona: "timer",
                titolo: "nativePageTimer",
                descrizione: "nativePageTimerDesc",
                voci: &[
                    // Scheda 0: Comportamento
                    vg("nativeSgStartStop", "input_method", "inputMethod", Tipo::Select(&[("space", "inputSpace"), ("manual", "inputManual")])),
                    v("hold_time", "holdTime", Tipo::Number { min: 0.0, max: 2.0, passo: 0.05, unita: "seconds" }),
                    v("stop_key", "stopKey", Tipo::Select(&[("any", "stopAny"), ("space", "stopSpace")])),
                    vag("nativeSgInspection", "inspection", "useInspection", "inspectionHint", Tipo::Bool),
                    v("inspection_alert", "inspectionAlert", Tipo::Select(&[("none", "alertNone"), ("visual", "alertVisual"), ("beep", "alertBeep"), ("voice", "alertVoice")])),
                    vg(
                        "nativeSgTiming",
                        "timer_update",
                        "timerUpdate",
                        Tipo::Select(&[("realtime", "updRealtime"), ("0.1", "updTenths"), ("seconds", "updSeconds"), ("solve", "updSolve"), ("none", "updNone")]),
                    ),
                    v("hide_while_timing", "hideWhileTiming", Tipo::Bool),
                    vag("nativeSgTimerScreen", "timer_averages", "nativeTimerAverages", "nativeTimerAveragesHint", Tipo::Kinds),
                    va(
                        "timer_bpa_wpa",
                        "nativeTimerBpaWpa",
                        "nativeTimerBpaWpaHint",
                        Tipo::Select(&[("off", "nativeBpaOff"), ("pb", "nativeBpaPb"), ("always", "nativeBpaAlways")]),
                    ),
                    va("timer_bpa_records", "nativeTimerBpaRecords", "nativeTimerBpaRecordsHint", Tipo::Kinds),
                    va("timer_show_raw", "nativeTimerShowRaw", "nativeTimerShowRawHint", Tipo::Bool),
                    vg("nativeSgFormatDisplay", "millis", "millis", Tipo::Bool),
                    v("decimal_sep", "decimalSep", Tipo::Segment(&[(".", "12.34"), (",", "12,34")])),
                    v("pct_decimals", "pctDecimals", Tipo::Bool),
                    va("int_unit", "intUnit", "intUnitHint", Tipo::Select(&[("cs", "intUnitCs"), ("s", "intUnitS"), ("ms", "intUnitMs")])),
                    // Scheda 1: Aspetto
                    vg_s(1, "nativeSgDisplayFont", "timer_font_family", "fontFamily", Tipo::Font(TIMER_FONTS)),
                    v_s(1, "timer_font_weight", "fontWeight", Tipo::Range { min: 300.0, max: 800.0, passo: 50.0, unita: "" }),
                    v_s(1, "timer_size", "sizeLabel", Tipo::Range { min: 50.0, max: 150.0, passo: 5.0, unita: "%" }),
                    v_s(1, "timer_glow", "timerGlow", Tipo::Bool),
                    vg_s(
                        1,
                        "nativeSgDisplayColors",
                        "colors.timer",
                        "timerColors",
                        Tipo::Colors {
                            gruppo: "colors",
                            colori: &[
                                ("timer_idle", "col_timer_idle"),
                                ("timer_hold", "col_timer_hold"),
                                ("timer_ready", "col_timer_ready"),
                                ("timer_running", "col_timer_running"),
                                ("timer_inspect", "col_timer_inspect"),
                                ("timer_inspect_late", "col_timer_inspect_late"),
                            ],
                        },
                    ),
                ],
            },
            PaginaT {
                id: "stackmat",
                icona: "mic",
                titolo: "stackmat",
                descrizione: "pageStackmatDesc",
                voci: &[
                    vag("nativeSgDevice", "stackmat_auto", "stackmatAuto", "stackmatAutoHint", Tipo::Bool),
                    v("stackmat_device", "stackmatDevice", Tipo::Speciale("device")),
                    v("stackmat_protocol", "stackmatProtocol", Tipo::Select(&[("stackmat", "Stackmat (SpeedStacks, QiYi, YJ)"), ("moyu", "MoYu")])),
                    vg("nativeSgSignal", "stackmat_use_header", "stackmatHeader", Tipo::Bool),
                    v("stackmat_channel", "stackmatChannel", Tipo::Segment(&[("0", "1"), ("1", "2")])),
                    v("stackmat_level", "stackmatLevel", Tipo::Speciale("level")),
                ],
            },
            PaginaT {
                id: "puzzle",
                icona: "cube",
                titolo: "nativePagePuzzle",
                descrizione: "nativePagePuzzleDesc",
                voci: &[
                    vg("nativeSgScramble", "scramble_click", "scrambleClick", Tipo::Select(&[("copy", "scrambleClickCopy"), ("next", "scrambleClickNext"), ("none", "scrambleClickNone")])),
                    v("scramble_font_family", "fontFamily", Tipo::Font(MONO_FONTS)),
                    v("scramble_font_max", "sizeMax", Tipo::Range { min: 12.0, max: 48.0, passo: 1.0, unita: "px" }),
                    v("scramble_font_min", "sizeMin", Tipo::Range { min: 8.0, max: 24.0, passo: 1.0, unita: "px" }),
                    v("scramble_bold", "bold", Tipo::Bool),
                    v("scramble_align", "alignment", Tipo::Segment(&[("left", "alignLeft"), ("center", "alignCenter"), ("right", "alignRight")])),
                    vg("nativeSgPreviewDisplay", "preview_show", "previewShow", Tipo::Bool),
                    v("preview_mode", "previewMode", Tipo::Segment(&[("3d", "3D"), ("2d", "2D")])),
                    va("preview_size", "nativePreviewSize", "nativePreviewSizeHint", Tipo::Range { min: 50.0, max: 200.0, passo: 5.0, unita: "%" }),
                    vg("nativeSgPreviewMotion", "preview_spin", "previewSpin", Tipo::Bool),
                    v("preview_spin_speed", "previewSpinSpeed", Tipo::Range { min: 1.0, max: 30.0, passo: 1.0, unita: "" }),
                    v("preview_arrows", "previewArrows", Tipo::Bool),
                    v("preview_arrow_ms", "previewArrowMs", Tipo::Range { min: 0.0, max: 1000.0, passo: 50.0, unita: "ms" }),
                    v("preview_arrow_pause", "previewArrowPause", Tipo::Range { min: 0.0, max: 10.0, passo: 0.5, unita: "seconds" }),
                    v("preview_reset_after_solve", "previewReset", Tipo::Bool),
                    vg("nativeSgPuzzleColors", "puzzle_color_target", "nativePuzzleColorTarget", Tipo::Speciale("puzzle_target")),
                    v("puzzle_colors.cube", "pzCube", Tipo::Colors { gruppo: "puzzle_colors", colori: &[("cube_U", "U"), ("cube_F", "F"), ("cube_R", "R"), ("cube_D", "D"), ("cube_L", "L"), ("cube_B", "B")] }),
                    v("puzzle_colors.skewb", "pzSkewb", Tipo::Colors { gruppo: "puzzle_colors", colori: &[("skewb_U", "U"), ("skewb_F", "F"), ("skewb_R", "R"), ("skewb_D", "D"), ("skewb_L", "L"), ("skewb_B", "B")] }),
                    v("puzzle_colors.pyra", "pzPyra", Tipo::Colors { gruppo: "puzzle_colors", colori: &[("pyra_F", "F"), ("pyra_L", "L"), ("pyra_R", "R"), ("pyra_D", "D")] }),
                    v(
                        "puzzle_colors.minx",
                        "pzMinx",
                        Tipo::Colors {
                            gruppo: "puzzle_colors",
                            colori: &[
                                ("minx_U", "U"),
                                ("minx_F", "F"),
                                ("minx_R", "R"),
                                ("minx_L", "L"),
                                ("minx_BL", "BL"),
                                ("minx_BR", "BR"),
                                ("minx_D", "D"),
                                ("minx_DR", "DR"),
                                ("minx_DL", "DL"),
                                ("minx_DBR", "DBR"),
                                ("minx_DBL", "DBL"),
                                ("minx_B", "B"),
                            ],
                        },
                    ),
                    v(
                        "puzzle_colors.fto",
                        "nativePzFto",
                        Tipo::Colors {
                            gruppo: "puzzle_colors",
                            colori: &[
                                ("fto_U", "U"),
                                ("fto_F", "F"),
                                ("fto_R", "R"),
                                ("fto_L", "L"),
                                ("fto_D", "D"),
                                ("fto_B", "B"),
                                ("fto_BR", "BR"),
                                ("fto_BL", "BL"),
                            ],
                        },
                    ),
                    v("puzzle_colors.sq1", "nativePzSq1", Tipo::Colors { gruppo: "puzzle_colors", colori: &[("sq1_U", "U"), ("sq1_F", "F"), ("sq1_R", "R"), ("sq1_D", "D"), ("sq1_L", "L"), ("sq1_B", "B")] }),
                    v("puzzle_colors.other", "pzOther", Tipo::Colors { gruppo: "puzzle_colors", colori: &[("clock_front", "pzClockFront"), ("clock_back", "pzClockBack"), ("puzzle_body", "pzBody")] }),
                ],
            },
        ],
    },
    GruppoT {
        titolo: "nativeGroupResults",
        pagine: &[
            PaginaT {
                id: "stats",
                icona: "bars",
                titolo: "nativePageStats",
                descrizione: "nativePageStatsDesc",
                voci: &[
                    vag("nativeSgStatsTable", "stats_averages", "averages", "nativeStatsAveragesHint", Tipo::List),
                    v("show_summary", "showSummary", Tipo::Bool),
                    v("list_newest_first", "listNewestFirst", Tipo::Bool),
                    vg("nativeSgSessions", "sessions_filter_event", "sessionsFilter", Tipo::Bool),
                    va("separate_mobile_sessions", "nativeSeparateMobileSessions", "nativeSeparateMobileSessionsHint", Tipo::Bool),
                    vg("nativeSgStatsCharts", "chart_show", "chartShow", Tipo::Bool),
                    v("chart_metrics", "chartMetrics", Tipo::Kinds),
                    v("chart_trend", "chartTrendSetting", Tipo::Bool),
                    va("large_view_fullscreen", "nativeLargeFullscreen", "nativeLargeFullscreenHint", Tipo::Bool),
                    vg("space", "dashboard_show", "dashboardShow", Tipo::Bool),
                    va("dashboard_position", "nativeSpacePosition", "nativeSpacePositionHint", Tipo::Segment(&[("solve", "nativeSpaceSolve"), ("bottom", "nativeSpaceBottom")])),
                    v("dashboard_widgets", "dashboardWidgets", Tipo::Speciale("widgets")),
                    v("improvement_ref", "improvementRef", Tipo::Select(&[("prev_day", "usualRef_prev_day"), ("week", "usualRef_week"), ("month", "usualRef_month"), ("year", "usualRef_year"), ("all", "usualRef_all")])),
                    va("dashboard_day_mean", "nativeDayMean", "nativeDayMeanHint", Tipo::Bool),
                    va("dashboard_period_mean", "nativePeriodMean", "nativePeriodMeanHint", Tipo::Bool),
                    vag(
                        "trainer",
                        "training_pick",
                        "pickOrder",
                        "trainerColorsHint",
                        Tipo::Select(&[("deck", "pickDeck"), ("random", "pickRandom"), ("real", "pickReal"), ("adaptive", "pickAdaptive")]),
                    ),
                ],
            },
            PaginaT {
                id: "notify",
                icona: "bell",
                titolo: "nativePageNotify",
                descrizione: "nativePageNotifyDesc",
                voci: &[
                    vg("nativeSgNotifyTriggers", "notify_records", "notifyRecords", Tipo::Bool),
                    v("notify_kinds", "notifyKinds", Tipo::Kinds),
                    v("notify_ever", "notifyEver", Tipo::Bool),
                    v("notify_day", "notifyDay", Tipo::Bool),
                    v("notify_week", "notifyWeek", Tipo::Bool),
                    v("notify_month", "notifyMonth", Tipo::Bool),
                    va("notify_session_only", "notifySessionOnly", "notifySessionOnlyHint", Tipo::Bool),
                    vg("nativeSgNotifyRank", "highlight_pb", "highlightPb", Tipo::Bool),
                    va("pb_rank_max", "pbRankMax", "pbRankMaxHint", Tipo::Number { min: 1.0, max: 10.0, passo: 1.0, unita: "" }),
                    v("notify_rank_kinds", "notifyRankKinds", Tipo::Kinds),
                    v("notify_goals", "notifyGoals", Tipo::Bool),
                    v("notification_seconds", "notificationSeconds", Tipo::Number { min: 1.0, max: 60.0, passo: 1.0, unita: "seconds" }),
                ],
            },
        ],
    },
    GruppoT {
        titolo: "setGroupLook",
        pagine: &[
            PaginaT {
                id: "theme",
                icona: "palette",
                titolo: "nativePageTheme",
                descrizione: "nativePageThemeDesc",
                voci: &[
                    v("theme", "theme", Tipo::Speciale("theme")),
                    vg(
                        "nativeSgThemeColors",
                        "colors.main",
                        "colorsTitle",
                        Tipo::Colors {
                            gruppo: "colors",
                            colori: &[
                                ("accent", "col_accent"),
                                ("text", "col_text"),
                                ("text_muted", "col_text_muted"),
                                ("panel", "col_panel"),
                                ("panel_border", "col_panel_border"),
                                ("selection", "col_selection"),
                                ("pb", "col_pb"),
                            ],
                        },
                    ),
                    vg("nativeSgBgCanvas", "colors.bg", "col_bg", Tipo::Colors { gruppo: "colors", colori: &[("bg", "col_bg"), ("glow1", "col_glow1"), ("glow2", "col_glow2")] }),
                    v("bg_gradient", "bgGradient", Tipo::Bool),
                    v("bg_glow", "bgGlow", Tipo::Range { min: 0.0, max: 200.0, passo: 5.0, unita: "%" }),
                    vg("nativeSgBgImage", "bg_image", "bgImage", Tipo::Speciale("bgimage")),
                    v("bg_image_opacity", "bgImageOpacity", Tipo::Range { min: 0.0, max: 100.0, passo: 5.0, unita: "%" }),
                    v(
                        "bg_image_mode",
                        "bgImageMode",
                        Tipo::Select(&[("cover", "bgCover"), ("contain", "bgContain"), ("stretch", "bgStretch"), ("center", "bgCenter"), ("tile", "bgTile")]),
                    ),
                    vg("nativeSgPanels", "panel_opacity", "panelOpacity", Tipo::Range { min: 20.0, max: 100.0, passo: 1.0, unita: "%" }),
                    v("corner_radius", "cornerRadius", Tipo::Range { min: 0.0, max: 28.0, passo: 1.0, unita: "px" }),
                ],
            },
            PaginaT {
                id: "interface",
                icona: "zoom",
                titolo: "nativePageInterface",
                descrizione: "nativePageInterfaceDesc",
                voci: &[
                    vg("nativeSgInterfaceScale", "ui_scale", "uiScale", Tipo::Passi { min: 50.0, max: 200.0, passo: 5.0, unita: "%" }),
                    v("ui_font_family", "fontFamily", Tipo::Font(UI_FONTS)),
                    v("ui_font_size", "uiFontSize", Tipo::Range { min: 8.0, max: 14.0, passo: 1.0, unita: "pt" }),
                    vg("nativeSgInterfaceMotion", "animations", "animations", Tipo::Bool),
                    v("animation_speed", "animationSpeed", Tipo::Range { min: 25.0, max: 300.0, passo: 25.0, unita: "%" }),
                    va("startup_animation", "nativeStartupAnimation", "nativeStartupAnimationHint", Tipo::Bool),
                ],
            },
        ],
    },
    GruppoT {
        titolo: "nativeGroupApp",
        pagine: &[
            PaginaT {
                id: "shortcuts",
                icona: "keyboard",
                titolo: "nativePageShortcuts",
                descrizione: "nativePageShortcutsDesc",
                voci: &[
                    vg("nativeScg_last", "shortcuts.pen_ok", "nativeSc_pen_ok", Tipo::Speciale("shortcut")),
                    vg("", "shortcuts.pen_plus2", "nativeSc_pen_plus2", Tipo::Speciale("shortcut")),
                    vg("", "shortcuts.pen_dnf", "nativeSc_pen_dnf", Tipo::Speciale("shortcut")),
                    vg("", "shortcuts.delete", "nativeSc_delete", Tipo::Speciale("shortcut")),
                    vg("", "shortcuts.show_solve", "nativeSc_show_solve", Tipo::Speciale("shortcut")),
                    vg("", "shortcuts.comment", "nativeSc_comment", Tipo::Speciale("shortcut")),
                    vg("", "shortcuts.dnf_no_time", "nativeSc_dnf_no_time", Tipo::Speciale("shortcut")),
                    vg("nativeScg_scramble", "shortcuts.scramble_prev", "nativeSc_scramble_prev", Tipo::Speciale("shortcut")),
                    vg("", "shortcuts.scramble_next", "nativeSc_scramble_next", Tipo::Speciale("shortcut")),
                    vg("", "shortcuts.scramble_copy", "nativeSc_scramble_copy", Tipo::Speciale("shortcut")),
                    vg("", "shortcuts.scramble_type", "nativeSc_scramble_type", Tipo::Speciale("shortcut")),
                    vg("nativeScg_sessions", "shortcuts.session_prev", "nativeSc_session_prev", Tipo::Speciale("shortcut")),
                    vg("", "shortcuts.session_next", "nativeSc_session_next", Tipo::Speciale("shortcut")),
                    vg("", "shortcuts.session_new", "nativeSc_session_new", Tipo::Speciale("shortcut")),
                    vg("", "shortcuts.event_menu", "nativeSc_event_menu", Tipo::Speciale("shortcut")),
                    vg("nativeScg_events", "shortcuts.event.333", "nativeSc_event.333", Tipo::Speciale("shortcut")),
                    vg("", "shortcuts.event.222", "nativeSc_event.222", Tipo::Speciale("shortcut")),
                    vg("", "shortcuts.event.444", "nativeSc_event.444", Tipo::Speciale("shortcut")),
                    vg("", "shortcuts.event.555", "nativeSc_event.555", Tipo::Speciale("shortcut")),
                    vg("", "shortcuts.event.666", "nativeSc_event.666", Tipo::Speciale("shortcut")),
                    vg("", "shortcuts.event.777", "nativeSc_event.777", Tipo::Speciale("shortcut")),
                    vg("", "shortcuts.event.333bf", "nativeSc_event.333bf", Tipo::Speciale("shortcut")),
                    vg("", "shortcuts.event.333fm", "nativeSc_event.333fm", Tipo::Speciale("shortcut")),
                    vg("", "shortcuts.event.333oh", "nativeSc_event.333oh", Tipo::Speciale("shortcut")),
                    vg("", "shortcuts.event.clock", "nativeSc_event.clock", Tipo::Speciale("shortcut")),
                    vg("", "shortcuts.event.minx", "nativeSc_event.minx", Tipo::Speciale("shortcut")),
                    vg("", "shortcuts.event.pyram", "nativeSc_event.pyram", Tipo::Speciale("shortcut")),
                    vg("", "shortcuts.event.skewb", "nativeSc_event.skewb", Tipo::Speciale("shortcut")),
                    vg("", "shortcuts.event.sq1", "nativeSc_event.sq1", Tipo::Speciale("shortcut")),
                    vg("", "shortcuts.event.444bf", "nativeSc_event.444bf", Tipo::Speciale("shortcut")),
                    vg("", "shortcuts.event.555bf", "nativeSc_event.555bf", Tipo::Speciale("shortcut")),
                    vg("", "shortcuts.event.fto", "nativeSc_event.fto", Tipo::Speciale("shortcut")),
                    vg("", "shortcuts.event.333corners", "nativeSc_event.333corners", Tipo::Speciale("shortcut")),
                    vg("", "shortcuts.event.333edges", "nativeSc_event.333edges", Tipo::Speciale("shortcut")),
                    vg("", "shortcuts.event.333lsls", "nativeSc_event.333lsls", Tipo::Speciale("shortcut")),
                    vg("", "shortcuts.event.222nobar", "nativeSc_event.222nobar", Tipo::Speciale("shortcut")),
                    vg("nativeScg_averages", "shortcuts.avg_ao5", "nativeSc_avg_ao5", Tipo::Speciale("shortcut")),
                    vg("", "shortcuts.avg_ao12", "nativeSc_avg_ao12", Tipo::Speciale("shortcut")),
                    vg("", "shortcuts.avg_ao100", "nativeSc_avg_ao100", Tipo::Speciale("shortcut")),
                    vg("", "shortcuts.avg_mo3", "nativeSc_avg_mo3", Tipo::Speciale("shortcut")),
                    vg("nativeScg_views", "shortcuts.chart", "nativeSc_chart", Tipo::Speciale("shortcut")),
                    vg("", "shortcuts.profile", "nativeSc_profile", Tipo::Speciale("shortcut")),
                    vg("", "shortcuts.stats", "nativeSc_stats", Tipo::Speciale("shortcut")),
                    vg("", "shortcuts.settings", "nativeSc_settings", Tipo::Speciale("shortcut")),
                    vg("", "shortcuts.trainer", "nativeSc_trainer", Tipo::Speciale("shortcut")),
                    vg("", "shortcuts.search", "nativeSc_search", Tipo::Speciale("shortcut")),
                    vg("", "shortcuts.input_method", "nativeSc_input_method", Tipo::Speciale("shortcut")),
                    vg("", "shortcuts.fullscreen", "nativeSc_fullscreen", Tipo::Speciale("shortcut")),
                    vg("", "shortcuts.focus", "nativeSc_focus", Tipo::Speciale("shortcut")),
                    vg("", "shortcuts.undo", "nativeSc_undo", Tipo::Speciale("shortcut")),
                    vg("", "shortcuts.redo", "nativeSc_redo", Tipo::Speciale("shortcut")),
                    vg("", "shortcuts.help", "nativeSc_help", Tipo::Speciale("shortcut")),
                ],
            },
            PaginaT {
                id: "data",
                icona: "database",
                titolo: "nativePageData",
                descrizione: "nativePageDataDesc",
                voci: &[
                    v("language", "language", Tipo::Segment(&[("it", "Italiano"), ("en", "English")])),
                    vag("nativeSgDataBackup", "data.backup", "backupTitle", "nativeBackupHint", Tipo::Speciale("backup")),
                    va("data.cstimer", "cstimerTitle", "cstimerHint", Tipo::Speciale("cstimer")),
                ],
            },
            PaginaT {
                id: "about",
                icona: "info",
                titolo: "nativePageAbout",
                descrizione: "nativePageAboutDesc",
                voci: &[
                    vg("nativeUpdates", "updates", "nativeUpdates", Tipo::Speciale("updates")),
                    vg("pageAbout", "about", "pageAbout", Tipo::Speciale("about")),
                ],
            },
        ],
    },
];

/// Le pagine senza "Ripristina questa pagina".
const SENZA_RIPRISTINO: &[&str] = &["account", "profile", "data", "about"];

fn pagine() -> impl Iterator<Item = &'static PaginaT> {
    GRUPPI.iter().flat_map(|g| g.pagine.iter())
}

fn voce_t(chiave: &str) -> Option<&'static VoceT> {
    pagine().flat_map(|p| p.voci.iter()).find(|v| v.chiave == chiave)
}

/// Il testo di una chiave: quelli dell'app Tauri, i pochi che esistono solo qui, oppure il nome
/// stesso (un testo uguale in ogni lingua: "12.34", "3D", "English").
fn testo(lang: Lang, chiave: &str) -> String {
    match chiave {
        "" => String::new(),
        "nativeGroupPersonal" => testi::t(lang, "Personale", "Personal"),
        "nativeGroupSolving" => testi::t(lang, "Risoluzione", "Solving"),
        "nativeGroupResults" => testi::t(lang, "Risultati", "Results"),
        "nativeGroupApp" => "App".to_owned(),
        "nativePageTimer" => "Timer".to_owned(),
        "nativePageTimerDesc" => testi::t(
            lang,
            "Comportamento, ispezione, formato dei tempi e aspetto del timer al centro.",
            "Behaviour, inspection, time format and look of the timer display.",
        ),
        "nativePagePuzzle" => testi::t(lang, "Scramble e puzzle", "Scramble and puzzle"),
        "nativePagePuzzleDesc" => testi::t(
            lang,
            "Il testo dello scramble, l'anteprima 2D/3D del puzzle e i colori delle facce.",
            "The scramble text, 2D/3D puzzle preview and face colours.",
        ),
        "nativePageStats" => testi::t(lang, "Sessioni e statistiche", "Sessions and statistics"),
        "nativePageStatsDesc" => testi::t(
            lang,
            "Lista dei tempi, medie, sessioni, grafici, Il tuo spazio e Algorithm trainer.",
            "Time list, averages, sessions, charts, Your space and Algorithm trainer.",
        ),
        "nativePageNotify" => testi::t(lang, "Record e notifiche", "Records and notifications"),
        "nativePageNotifyDesc" => testi::t(
            lang,
            "Evidenziazione dei PB, avvisi dei record, obiettivi e durata delle notifiche.",
            "PB highlights, record alerts, goals and notification duration.",
        ),
        "nativePageTheme" => testi::t(lang, "Tema e sfondo", "Theme and background"),
        "nativePageThemeDesc" => testi::t(
            lang,
            "Tema, colori dell'interfaccia, sfondo, immagine e pannelli in vetro.",
            "Theme presets, interface colours, background, wallpaper and glass panels.",
        ),
        "nativePageInterface" => testi::t(lang, "Interfaccia", "Interface"),
        "nativePageInterfaceDesc" => testi::t(
            lang,
            "Scala dell'interfaccia, carattere di sistema e animazioni.",
            "Interface scale, system font and motion.",
        ),
        "nativePageData" => testi::t(lang, "Generali e dati", "General and data"),
        "nativePageDataDesc" => testi::t(
            lang,
            "Lingua dell'app, backup completi e importazione da csTimer.",
            "App language, full backups and csTimer import.",
        ),
        "nativePageAbout" => testi::t(lang, "Info e aggiornamenti", "About and updates"),
        "nativePageAboutDesc" => testi::t(
            lang,
            "Versione installata, aggiornamenti su GitHub, crediti e documenti legali.",
            "Installed version, GitHub updates, credits and legal documents.",
        ),
        "nativeSgTimerScreen" => testi::t(lang, "Schermata del timer", "Timer screen"),
        "nativeSgScramble" => "Scramble".to_owned(),
        "nativeSgSessions" => testi::t(lang, "Sessioni", "Sessions"),
        "nativeSgPanels" => testi::t(lang, "Pannelli", "Panels"),
        "nativeSgInterfaceScale" => testi::t(lang, "Scala e testo", "Scale and text"),
        "nativeSgInterfaceMotion" => testi::t(lang, "Movimento", "Motion"),
        "nativeSgDataBackup" => testi::t(lang, "Backup e importazione", "Backup and import"),
        "nativeTimerTabBehavior" => testi::t(lang, "Comportamento", "Behaviour"),
        "nativeTimerTabLook" => testi::t(lang, "Aspetto", "Appearance"),
        "nativePuzzleColorTarget" => "Puzzle".to_owned(),
        "nativeLargeFullscreen" => testi::t(lang, "Profilo, statistiche e grafico grande a schermo intero", "Profile, statistics and large chart in full screen"),
        "nativeLargeFullscreenHint" => testi::t(
            lang,
            "Si aprono sempre a schermo intero; altrimenti dentro la finestra (F11 cambia).",
            "They always open in full screen; otherwise inside the window (F11 switches).",
        ),
        // Dove sta "Il tuo spazio" nella colonna destra (`app.slint`, `spazio-in-fondo`).
        "nativeSpacePosition" => testi::t(lang, "Posizione", "Position"),
        "nativeSpacePositionHint" => testi::t(
            lang,
            "In alto sta subito sotto i dati della solve, in fondo sul bordo basso della finestra. Con la finestra stretta ha la sua scheda.",
            "At the top it sits right below the solve's details, at the bottom on the lower edge of the window. In a narrow window it has its own tab.",
        ),
        "nativeSpaceSolve" => testi::t(lang, "In alto", "Top"),
        "nativeSpaceBottom" => testi::t(lang, "In fondo", "Bottom"),
        // Nella nativa il puzzle è grande in proporzione al tempo (`centro.slint`).
        "nativePreviewSize" => testi::t(lang, "Grandezza rispetto al tempo", "Size compared with the time"),
        "nativePreviewSizeHint" => testi::t(
            lang,
            "Il puzzle cresce e cala insieme al tempo: la proporzione resta la stessa su ogni schermo e a ogni misura della finestra.",
            "The puzzle grows and shrinks with the time, so the proportion stays the same on every screen and at every window size.",
        ),
        // Nella nativa il backup si salva dove si sceglie (nell'app Tauri finiva in Download).
        "nativeBackupHint" => testi::t(
            lang,
            "Il backup è un file con sessioni, solve, impostazioni, obiettivi e gare: scegli tu dove salvarlo. Si ripristinano anche i backup dell'app precedente.",
            "The backup is a file with sessions, solves, settings, goals and competitions: you choose where to save it. Backups from the previous app can be restored too.",
        ),
        "nativeAccount" => "Account".to_owned(),
        "nativeAccountDesc" => testi::t(
            lang,
            "Accedi per sincronizzare sessioni, tempi, obiettivi, gare, impostazioni e profilo su più dispositivi.",
            "Sign in to sync sessions, solves, goals, competitions, settings and profile across devices.",
        ),
        "nativeUpdates" => testi::t(lang, "Aggiornamenti", "Updates"),
        "nativeUpdatesDesc" => testi::t(
            lang,
            "Controlla se è uscita una nuova versione di LookAhead su GitHub e scarica l'installer aggiornato.",
            "Check if a newer LookAhead release is available on GitHub and download the updated installer.",
        ),
        "nativeStartupAnimation" => testi::t(lang, "Animazione d'avvio", "Startup animation"),
        "nativeStartupAnimationHint" => testi::t(lang, "Logo animato all'apertura dell'app.", "Animated logo when opening the app."),
        "nativePzFto" => "FTO".to_owned(),
        "nativePzSq1" => "Square-1".to_owned(),
        "nativeDayMean" => testi::t(lang, "Media di oggi", "Today's mean"),
        "nativeDayMeanHint" => testi::t(lang, "Nella carta \"Rispetto al solito\".", "In the \"Compared with usual\" card."),
        "nativePeriodMean" => testi::t(lang, "Media del periodo", "Period mean"),
        "nativePeriodMeanHint" => testi::t(
            lang,
            "La media del periodo scelto per il confronto, nella carta \"Rispetto al solito\".",
            "The mean of the period chosen for the comparison, in the \"Compared with usual\" card.",
        ),
        "nativeTimerAverages" => testi::t(lang, "Medie sotto il tempo", "Averages below the time"),
        "nativeTimerAveragesHint" => testi::t(lang, "Le pillole in fondo alla schermata del timer.", "The pills at the bottom of the timer screen."),
        "nativeTimerBpaWpa" => testi::t(lang, "BPA e WPA", "BPA and WPA"),
        "nativeTimerBpaWpaHint" => testi::t(
            lang,
            "Migliore e peggiore media possibile sopra le pillole e al passaggio del mouse.",
            "Best and worst possible average above the pills and on hover.",
        ),
        "nativeTimerBpaRecords" => testi::t(lang, "Tempi necessari per i record", "Times needed for records"),
        "nativeTimerBpaRecordsHint" => testi::t(
            lang,
            "Mostra sopra le medie il tempo necessario nella prossima solve per battere il record di ciascuna media scelta, quando raggiungibile.",
            "Shows above the averages the time needed on the next solve to beat the record of each selected average, whenever reachable.",
        ),
        "nativeBpaOff" => testi::t(lang, "Spento", "Off"),
        "nativeBpaPb" => testi::t(lang, "Zona PB", "PB pace"),
        "nativeBpaAlways" => testi::t(lang, "Sempre", "Always"),
        "nativeStatsAveragesHint" => testi::t(
            lang,
            "Medie nella tabella dei record (compaiono quando la sessione ha abbastanza solve).",
            "Averages shown in the records table (appear once the session has enough solves).",
        ),
        "nativeSeparateMobileSessions" => testi::t(lang, "Tieni separate le sessioni mobile", "Keep mobile sessions separate"),
        "nativeSeparateMobileSessionsHint" => testi::t(
            lang,
            "Impedisce di fare solve sul telefono in una sessione del PC e viceversa.",
            "Prevents making solves on mobile in a desktop session and vice versa.",
        ),
        "nativeProfileDesc" => testi::t(
            lang,
            "Foto, nome, presentazione, ID WCA e preferenze della vetrina del profilo.",
            "Photo, name, bio, WCA ID and profile showcase preferences.",
        ),
        "nativeSgProfileIdentity" => testi::t(lang, "Identità", "Identity"),
        "nativeSgProfileShowcase" => testi::t(lang, "Cubo e vetrina", "Cube and showcase"),
        "nativeProfilePhoto" => testi::t(lang, "Foto del profilo", "Profile photo"),
        "nativeProfilePhotoHint" => testi::t(lang, "Immagine mostrata nella colonna sinistra del Profilo.", "Image displayed on the left column of Profile."),
        "nativeProfileName" => testi::t(lang, "Nome", "Name"),
        "nativeProfileBio" => testi::t(lang, "Presentazione", "Bio"),
        "nativeProfileWca" => testi::t(lang, "ID WCA", "WCA ID"),
        "nativeProfileMainEvent" => testi::t(lang, "Evento principale", "Main event"),
        "nativeProfileMainCube" => testi::t(lang, "Cubo principale", "Main cube"),
        "nativeProfileIcons" => testi::t(lang, "Aspetto della vetrina", "Showcase display"),
        "nativeSgStartStop" => testi::t(lang, "Avvio e arresto", "Start and stop"),
        "nativeSgInspection" => testi::t(lang, "Ispezione WCA", "WCA inspection"),
        "nativeSgTiming" => testi::t(lang, "Durante la solve", "While solving"),
        "nativeSgFormatDisplay" => testi::t(lang, "Formato dei numeri", "Number format"),
        "nativeSgFormatManual" => testi::t(lang, "Inserimento manuale", "Manual input"),
        "nativeSgDevice" => testi::t(lang, "Dispositivo e protocollo", "Device and protocol"),
        "nativeSgSignal" => testi::t(lang, "Segnale audio", "Audio signal"),
        "nativeSgBehavior" => testi::t(lang, "Interazione", "Interaction"),
        "nativeSgTypography" => testi::t(lang, "Aspetto del testo", "Typography"),
        "nativeSgPreviewDisplay" => testi::t(lang, "Visualizzazione", "Display"),
        "nativeSgPreviewMotion" => testi::t(lang, "Rotazione e controlli", "Spin and controls"),
        "nativeSgPuzzleColors" => testi::t(lang, "Colori dei puzzle", "Puzzle colours"),
        "nativeSgStatsTable" => testi::t(lang, "Medie e lista dei tempi", "Averages and time list"),
        "nativeSgStatsCharts" => testi::t(lang, "Grafici e viste", "Charts and views"),
        "nativeSgSpaceLayout" => testi::t(lang, "Disposizione e riquadri", "Layout and widgets"),
        "nativeSgSpaceUsual" => testi::t(lang, "Rispetto al solito", "Compared with usual"),
        "nativeSgNotifyTriggers" => testi::t(lang, "Avvisi dei record", "Record notifications"),
        "nativeSgNotifyRank" => testi::t(lang, "Classifica, obiettivi e durata", "Ranking, goals and duration"),
        "nativeSgThemeColors" => testi::t(lang, "Personalizza i colori", "Customise colours"),
        "nativeSgBgCanvas" => testi::t(lang, "Sfondo e bagliori", "Background and glows"),
        "nativeSgBgImage" => testi::t(lang, "Immagine di sfondo", "Background image"),
        "nativeSgBgMotion" => testi::t(lang, "Pannelli e movimento", "Panels and motion"),
        "nativeSgDisplayFont" => testi::t(lang, "Carattere e dimensione", "Font and size"),
        "nativeSgDisplayColors" => testi::t(lang, "Colori del timer", "Timer state colours"),
        "nativeTimerShowRaw" => testi::t(lang, "Tempo del timer accanto", "Timer time beside display"),
        "nativeTimerShowRawHint" => testi::t(
            lang,
            "Mostra il tempo senza penalità più piccolo a destra del tempo (come su csTimer) quando c'è un +2 o un DNF.",
            "Shows the unpenalised time smaller to the right of the timer (like csTimer) when there is a +2 or DNF.",
        ),
        "nativePageShortcuts" => testi::t(lang, "Scorciatoie da tastiera", "Keyboard shortcuts"),
        "nativePageShortcutsDesc" => testi::t(
            lang,
            "Valgono a timer fermo. Fai clic su una combinazione per cambiarla, poi premi i tasti; la barra ed Esc restano del timer.",
            "They work while the timer is stopped. Click a combination to change it, then press the keys; Space and Esc stay with the timer.",
        ),
        k if k.starts_with("nativeScg_") => crate::scorciatoie::nome_gruppo(lang, &k["nativeScg_".len()..]),
        k if k.starts_with("nativeSc_") => crate::scorciatoie::nome(lang, &k["nativeSc_".len()..]),
        _ if crate::i18n::esiste(chiave) => tr(lang, chiave),
        _ => chiave.to_owned(),
    }
}

/// Un valore come testo, come lo scrive l'app Tauri (`String(value)`): 100, 0.55, "space".
fn come_testo(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Number(n) => match n.as_i64() {
            Some(i) => i.to_string(),
            None => n.as_f64().map(|f| f.to_string()).unwrap_or_default(),
        },
        Value::Bool(b) => b.to_string(),
        _ => String::new(),
    }
}

/// Un numero come valore JSON: intero se lo è.
fn numero_json(n: f64) -> Value {
    if n.fract() == 0.0 && n.abs() < 1e15 { Value::from(n as i64) } else { Value::from(n) }
}

/// Un numero scritto in un campo: "125", " 125 % ", "12,5".
fn numero_scritto(testo: &str) -> Option<f64> {
    testo.trim().trim_end_matches('%').trim().replace(',', ".").parse::<f64>().ok().filter(|n| n.is_finite())
}

/// Il valore di una scelta con il tipo del predefinito (numero o testo).
fn valore_scelta(chiave: &str, id: &str) -> Value {
    match Settings::default_of(chiave) {
        Some(Value::Number(_)) => id.parse::<f64>().map(numero_json).unwrap_or_else(|_| Value::from(id)),
        Some(Value::Bool(_)) => Value::Bool(id == "true"),
        _ => Value::from(id),
    }
}

/// Divide le pastiglie in righe larghe al massimo `massimo` px (`.chips`: `flex-wrap`, 400 px):
/// la larghezza di un testo si stima dai caratteri.
fn in_righe(voci: Vec<Voce>, fs: f32, massimo: f32) -> Vec<RigaVoci> {
    let largo = |v: &Voce| 24.0 + v.testo.chars().count() as f32 * fs * 0.56;
    let mut righe: Vec<Vec<Voce>> = Vec::new();
    let mut usato = 0.0;
    for v in voci {
        let w = largo(&v);
        match righe.last_mut() {
            Some(riga) if usato + 6.0 + w <= massimo => {
                usato += 6.0 + w;
                riga.push(v);
            }
            _ => {
                usato = w;
                righe.push(vec![v]);
            }
        }
    }
    righe.into_iter().map(|r| RigaVoci { voci: ModelRc::new(VecModel::from(r)) }).collect()
}

/// Cosa cambia scegliendo un tema: il tema e tutti i suoi colori, nient'altro. Sfumatura dello
/// sfondo e trasparenza dei pannelli (`gradient` e `panel_opacity` del tema) restano quelle
/// scelte in "Sfondo e pannelli": diverso apposta dalle app Python e Tauri, dove il tema le
/// riportava alle sue (segnalato come bug dall'utente il 19 novembre).
fn coppie_tema(nome: &str) -> Option<Vec<(String, Value)>> {
    Settings::theme(nome)?;
    Some(vec![("theme".to_owned(), Value::from(nome)), ("colors".to_owned(), Value::Object(colori_tema(nome)))])
}

/// La parola più lunga di un nome (in caratteri): la misura sotto cui il nome si spezzerebbe.
fn parola_lunga(nome: &str) -> &str {
    nome.split_whitespace().rev().max_by_key(|p| p.chars().count()).unwrap_or("")
}

/// I colori di un tema (le sole voci "#...").
fn colori_tema(nome: &str) -> Map<String, Value> {
    Settings::theme(nome)
        .or_else(|| Settings::theme("dark"))
        .map(|t| t.iter().filter(|(_, v)| v.as_str().is_some_and(|s| s.starts_with('#'))).map(|(k, v)| (k.clone(), v.clone())).collect())
        .unwrap_or_default()
}

fn esadecimale(c: slint::Color) -> String {
    format!("#{:02x}{:02x}{:02x}", c.red(), c.green(), c.blue())
}

/// Parole chiave bilingui per trovare una voce anche con termini comuni.
fn parole_chiave(chiave: &str) -> &'static str {
    match chiave {
        "account" => "account cloud sync google email password accedi login",
        "profile_photo" | "profile_name" | "profile_bio" | "profile_wca" | "profile_main_event" | "profile_main_cube" | "profile_showcase_icons" => {
            "profilo profile avatar foto nome bio wca cubo vetrina"
        }
        "input_method" | "hold_time" | "stop_key" => "spazio barra tastiera manuale timer start stop attesa",
        "inspection" | "inspection_alert" => "ispezione inspection wca 15s 8s 12s beep voce voice",
        "timer_update" | "hide_while_timing" => "aggiornamento update nascondi hide durante solve",
        "timer_averages" | "timer_bpa_wpa" | "timer_bpa_records" => "ao5 ao12 mo3 medie averages pillole bpa wpa pb record target",
        "timer_show_raw" => "raw senza penalita cstimer +2 dnf accanto",
        "millis" | "decimal_sep" | "pct_decimals" | "int_unit" => "millesimi decimali formato format virgola punto centesimi",
        "timer_font_family" | "timer_font_weight" | "timer_size" | "timer_glow" | "colors.timer" => {
            "font carattere dimensione grandezza bagliore colore color timer tempo"
        }
        "stackmat_auto" | "stackmat_device" | "stackmat_protocol" | "stackmat_use_header" | "stackmat_channel" | "stackmat_level" => {
            "stackmat moyu qiyi yj speedstacks audio microfono mic ingresso canale segnale"
        }
        "scramble_click" | "scramble_font_family" | "scramble_font_max" | "scramble_font_min" | "scramble_bold" | "scramble_align" => {
            "scramble copia copy font carattere grassetto allineamento"
        }
        "preview_show" | "preview_mode" | "preview_size" | "preview_spin" | "preview_spin_speed" | "preview_arrows" | "preview_arrow_ms" | "preview_arrow_pause" | "preview_reset_after_solve" => {
            "anteprima preview 3d 2d cubo cube puzzle rotazione spin frecce"
        }
        k if k.starts_with("puzzle_colors.") => "colori facce sticker cube skewb pyra minx fto sq1 square-1 clock",
        "stats_averages" | "show_summary" | "list_newest_first" => "medie ao5 ao12 ao100 tabella lista riepilogo",
        "sessions_filter_event" | "separate_mobile_sessions" => "sessioni evento mobile telefono phone sync",
        "chart_show" | "chart_metrics" | "chart_trend" | "large_view_fullscreen" => "grafico chart andamento tendenza trend schermo intero fullscreen",
        "dashboard_show" | "dashboard_position" | "dashboard_widgets" | "improvement_ref" | "dashboard_day_mean" | "dashboard_period_mean" => {
            "spazio dashboard widget streak attivita obiettivi solito confronto"
        }
        "training_pick" => "trainer algoritmi algorithm pll oll zbll casi",
        "notify_records" | "notify_kinds" | "notify_ever" | "notify_day" | "notify_week" | "notify_month" | "notify_session_only" | "highlight_pb" | "pb_rank_max" | "notify_rank_kinds" | "notify_goals" | "notification_seconds" => {
            "record pb pb2 notifiche avvisi alerts obiettivi goals classifica"
        }
        "theme" | "colors.main" => "tema theme scuro chiaro grafite midnight cstimer colori accento",
        "colors.bg" | "bg_gradient" | "bg_glow" | "bg_image" | "bg_image_opacity" | "bg_image_mode" => {
            "sfondo background wallpaper foto immagine opacita bagliore gradiente"
        }
        "panel_opacity" | "corner_radius" => "pannelli vetro glass opacita trasparenza angoli raggio",
        "ui_scale" | "ui_font_family" | "ui_font_size" => "scala scale zoom interfaccia font carattere testo text",
        "animations" | "animation_speed" | "startup_animation" => "animazioni motion movimento velocita avvio intro",
        "language" => "lingua language italiano english",
        "data.backup" | "data.cstimer" => "backup esporta export ripristina restore importa import cstimer json",
        "updates" => "aggiornamenti update versione version github installer",
        k if k.starts_with("shortcuts.") => "scorciatoie shortcuts tasti keys tastiera keyboard hotkey combinazione",
        "about" => "informazioni about versione privacy termini licenze slint crediti",
        _ => "",
    }
}

/// Rende visibili le opzioni dipendenti solo quando l'opzione principale è attiva (fuori dalla ricerca).
fn visibile_voce(chiave: &str, st: &Settings, puzzle_colore: &str) -> bool {
    match chiave {
        "hold_time" | "stop_key" => st.str("input_method") != "manual",
        "inspection_alert" => st.bool("inspection"),
        "timer_bpa_records" => st.str("timer_bpa_wpa") != "off",
        "preview_mode" | "preview_size" | "preview_spin" | "preview_arrows" | "preview_reset_after_solve" => st.bool("preview_show"),
        "preview_spin_speed" => st.bool("preview_show") && st.bool("preview_spin"),
        "preview_arrow_ms" | "preview_arrow_pause" => st.bool("preview_show") && st.bool("preview_arrows"),
        k if k.starts_with("puzzle_colors.") => k == format!("puzzle_colors.{puzzle_colore}"),
        "chart_metrics" | "chart_trend" => st.bool("chart_show"),
        "dashboard_position" | "dashboard_widgets" | "improvement_ref" | "dashboard_day_mean" | "dashboard_period_mean" => st.bool("dashboard_show"),
        "notify_kinds" | "notify_ever" | "notify_day" | "notify_week" | "notify_month" | "notify_session_only" => st.bool("notify_records"),
        "notification_seconds" => st.bool("notify_records") || st.bool("notify_goals"),
        "bg_glow" => st.bool("bg_gradient"),
        "bg_image_opacity" | "bg_image_mode" => !st.str("bg_image").is_empty(),
        "animation_speed" => st.bool("animations"),
        _ => true,
    }
}

/// Risolve sia gli ID attuali sia i vecchi ID di pagina (es. "personal", "display", "updates").
fn risolvi_pagina(id: &str) -> (&'static str, Option<i32>) {
    match id {
        "format" => ("timer", Some(0)),
        "display" => ("timer", Some(1)),
        "modes" | "personal" => ("stats", None),
        "scramble" | "preview" => ("puzzle", None),
        "background" => ("theme", None),
        "scale" => ("interface", None),
        "language" => ("data", None),
        "updates" => ("about", None),
        _ => (pagine().find(|p| p.id == id).map(|p| p.id).unwrap_or("timer"), None),
    }
}

fn valori_uguali(a: &Value, b: &Value) -> bool {
    match (a.as_f64(), b.as_f64()) {
        (Some(x), Some(y)) => (x - y).abs() < 1e-6,
        _ => a == b,
    }
}

/// Lo stato della finestra: pagina scelta, ricerca, dispositivi audio e le righe mostrate.
#[derive(Default)]
pub(super) struct Impostazioni {
    pagina: String,
    timer_scheda: i32,
    puzzle_colore: String,
    ricerca: String,
    dispositivi: Option<Vec<String>>,
    /// Le pagine mostrate: id e, per ognuna, le righe con la firma dei loro dati.
    mostrate: Vec<(String, Rc<VecModel<VoceImp>>, Vec<String>)>,
    modello: Option<Rc<VecModel<PaginaImp>>>,
    /// Una finestra dei file di Windows è aperta (si sceglie una cosa alla volta).
    file_aperto: bool,
}

/// Perché si è aperta la finestra dei file.
#[derive(Clone, Copy)]
pub(super) enum Scopo {
    Sfondo,
    Backup,
    Ripristino,
    RipristinoBenvenuto,
    CsTimer,
}

impl App {
    /// Apre le impostazioni su una pagina ("Personalizza" di "Il tuo spazio": `stats`, "Modifica" del Profilo: `profile`).
    pub fn apri_impostazioni_su(&self, pagina: &str) {
        if self.occupato() {
            return;
        }
        self.intro_finisci(false);
        let (id, scheda) = risolvi_pagina(pagina);
        {
            let mut s = self.imp.borrow_mut();
            s.pagina = id.to_owned();
            if let Some(t) = scheda {
                s.timer_scheda = t;
            }
        }
        self.apri_impostazioni();
    }

    /// Apre le impostazioni (a timer fermo), sulla pagina di prima.
    pub fn apri_impostazioni(&self) {
        let Some(ui) = self.ui.upgrade() else { return };
        if self.occupato() || ui.global::<Imp>().get_aperta() {
            return;
        }
        self.intro_finisci(false);
        {
            let mut s = self.imp.borrow_mut();
            if s.pagina.is_empty() {
                s.pagina = "timer".into();
            }
            if s.puzzle_colore.is_empty() {
                s.puzzle_colore = "cube".into();
            }
            s.ricerca.clear();
            s.dispositivi = None;
            s.mostrate.clear();
        }
        ui.global::<Imp>().set_aperta(true);
        ui.global::<Imp>().set_nota_scorciatoie(Default::default());
        self.imp_aggiorna();
        ui.invoke_apri_impostazioni();
    }

    pub fn chiudi_impostazioni(&self) {
        let Some(ui) = self.ui.upgrade() else { return };
        let era_aggiornamenti = self.imp.borrow().pagina == "about";
        ui.global::<Imp>().set_aperta(false);
        ui.global::<Imp>().set_scelta_aperta(false);
        ui.invoke_riprendi_tasti();
        if era_aggiornamenti {
            self.aggiornamenti_annulla_popup_pendente();
        } else {
            self.aggiornamenti_apri_popup_se_libero();
        }
    }

    pub fn imp_pagina(&self, id: &str) {
        if let Some(ui) = self.ui.upgrade() {
            ui.global::<Imp>().set_nota_scorciatoie(Default::default());
        }
        let (risolta, scheda) = risolvi_pagina(id);
        {
            let mut s = self.imp.borrow_mut();
            s.pagina = risolta.to_owned();
            if let Some(t) = scheda {
                s.timer_scheda = t;
            }
            s.ricerca.clear();
        }
        self.imp_aggiorna();
    }

    pub fn imp_scheda(&self, id: &str) {
        let idx = id.parse::<i32>().unwrap_or(0).clamp(0, 1);
        self.imp.borrow_mut().timer_scheda = idx;
        self.imp_aggiorna();
    }

    pub fn imp_cerca(&self, testo: &str) {
        self.imp.borrow_mut().ricerca = testo.trim().to_lowercase();
        self.imp_aggiorna();
    }

    fn imp_pagina_modificata(&self, pagina: &str) -> bool {
        let Some(p) = pagine().find(|p| p.id == pagina) else { return false };
        let core = self.core.borrow();
        let st = core.settings();
        let tema_ora = st.str("theme");
        for v in p.voci {
            match (v.tipo, v.chiave) {
                (Tipo::Colors { gruppo, colori }, _) => {
                    let base = if gruppo == "colors" {
                        Some(colori_tema(tema_ora))
                    } else {
                        Settings::default_of("puzzle_colors").and_then(Value::as_object).cloned()
                    };
                    if let (Some(mappa), Some(base)) = (st.get(gruppo).as_object(), base) {
                        for (k, _) in colori {
                            if let Some(def) = base.get(*k) {
                                if mappa.get(*k).is_some_and(|cur| !valori_uguali(cur, def)) {
                                    return true;
                                }
                            }
                        }
                    }
                }
                (_, "bg_image") => {
                    if !st.str("bg_image").is_empty() {
                        return true;
                    }
                }
                (Tipo::Speciale("shortcut"), _) => {
                    if Settings::default_of("shortcuts").is_some_and(|d| st.get("shortcuts") != d) {
                        return true;
                    }
                }
                (Tipo::Speciale("level" | "backup" | "cstimer" | "about" | "account" | "updates" | "profile_photo" | "profile_text" | "profile_event" | "profile_icons" | "puzzle_target"), _) => {}
                (_, chiave) if chiave != "language" => {
                    if let Some(def) = Settings::default_of(chiave) {
                        if !valori_uguali(st.get(chiave), def) {
                            return true;
                        }
                    }
                }
                _ => {}
            }
        }
        false
    }

    /// Ridisegna la finestra (se è aperta): navigazione, pagine, temi, testi.
    pub(super) fn imp_aggiorna(&self) {
        let Some(ui) = self.ui.upgrade() else { return };
        let g = ui.global::<Imp>();
        if !g.get_aperta() {
            return;
        }
        let lang = self.lang.get();
        let (pagina, timer_scheda, puzzle_colore, parole) = {
            let mut s = self.imp.borrow_mut();
            if s.puzzle_colore.is_empty() {
                s.puzzle_colore = "cube".into();
            }
            (s.pagina.clone(), s.timer_scheda, s.puzzle_colore.clone(), s.ricerca.clone())
        };
        let ha = |s: &str| s.to_lowercase().contains(&parole);
        let voci_con_sg = |p: &'static PaginaT| -> Vec<(&'static str, &'static VoceT)> {
            let mut sg = "";
            p.voci
                .iter()
                .map(|v| {
                    if !v.sottogruppo.is_empty() {
                        sg = v.sottogruppo;
                    }
                    (sg, v)
                })
                .collect()
        };
        let trovate = |gruppo_nome: &str, p: &'static PaginaT| -> Vec<(&'static str, &'static VoceT)> {
            let titolo = testo(lang, p.titolo);
            voci_con_sg(p)
                .into_iter()
                .filter(|(sg, v)| {
                    v.chiave != "puzzle_color_target"
                        && (ha(gruppo_nome)
                            || ha(&titolo)
                            || (!sg.is_empty() && ha(&testo(lang, sg)))
                            || ha(&testo(lang, v.etichetta))
                            || ha(v.chiave)
                            || ha(parole_chiave(v.chiave))
                            || (!v.aiuto.is_empty() && ha(&testo(lang, v.aiuto))))
                })
                .collect()
        };
        // le pagine da mostrare: quella scelta, o (cercando) quelle con qualche voce trovata
        let scelte: Vec<(&'static str, &'static PaginaT, Vec<(&'static str, &'static VoceT)>)> = if parole.is_empty() {
            let core = self.core.borrow();
            let st = core.settings();
            GRUPPI
                .iter()
                .flat_map(|gr| gr.pagine.iter().map(move |p| (gr.titolo, p)))
                .filter(|(_, p)| p.id == pagina)
                .map(|(gr_t, p)| {
                    let voci = voci_con_sg(p)
                        .into_iter()
                        .filter(|(_, v)| (p.id != "timer" || v.scheda == timer_scheda as u8) && visibile_voce(v.chiave, st, &puzzle_colore))
                        .collect();
                    (gr_t, p, voci)
                })
                .collect()
        } else {
            GRUPPI
                .iter()
                .flat_map(|gr| gr.pagine.iter().map(move |p| (gr.titolo, p)))
                .map(|(gr_t, p)| {
                    let gn = testo(lang, gr_t);
                    (gr_t, p, trovate(&gn, p))
                })
                .filter(|(_, _, v)| !v.is_empty())
                .collect()
        };

        // navigazione
        let mut nav = Vec::new();
        for gruppo in GRUPPI {
            for (i, p) in gruppo.pagine.iter().enumerate() {
                nav.push(Voce {
                    id: p.id.into(),
                    testo: testo(lang, p.titolo).into(),
                    icona: p.icona.into(),
                    gruppo: if i == 0 { testo(lang, gruppo.titolo).to_uppercase().into() } else { Default::default() },
                    scelta: parole.is_empty() && p.id == pagina,
                    attiva: parole.is_empty() || scelte.iter().any(|(_, s, _)| s.id == p.id),
                    ..Default::default()
                });
            }
        }
        g.set_nav(ModelRc::new(VecModel::from(nav)));
        g.set_cercando(!parole.is_empty());
        g.set_ripristinabile(parole.is_empty() && !SENZA_RIPRISTINO.contains(&pagina.as_str()));
        g.set_pagina_modificata(parole.is_empty() && self.imp_pagina_modificata(&pagina));

        if parole.is_empty() && pagina == "timer" {
            let schede = vec![
                Voce { id: "0".into(), testo: testo(lang, "nativeTimerTabBehavior").into(), scelta: timer_scheda == 0, attiva: true, ..Default::default() },
                Voce { id: "1".into(), testo: testo(lang, "nativeTimerTabLook").into(), scelta: timer_scheda == 1, attiva: true, ..Default::default() },
            ];
            g.set_schede_pagina(ModelRc::new(VecModel::from(schede)));
            g.set_scheda_pagina(timer_scheda);
        } else {
            g.set_schede_pagina(ModelRc::default());
            g.set_scheda_pagina(0);
        }

        // le righe raggruppate in carte per sottogruppo: sul posto se le carte sono le stesse di prima
        struct Carta<'a> {
            chiave: String,
            gruppo: String,
            titolo: String,
            descrizione: String,
            sottogruppo: String,
            voci: Vec<(VoceImp, String)>,
            _p: std::marker::PhantomData<&'a ()>,
        }
        let mut carte: Vec<Carta<'_>> = Vec::new();
        for (gr_t, p, voci) in &scelte {
            let mut gruppi_pagina: Vec<(&'static str, Vec<&'static VoceT>)> = Vec::new();
            for &(sg, v) in voci {
                match gruppi_pagina.last_mut() {
                    Some((ultimo_sg, lista)) if *ultimo_sg == sg => lista.push(v),
                    _ => gruppi_pagina.push((sg, vec![v])),
                }
            }
            for (idx, (sg, lista)) in gruppi_pagina.into_iter().enumerate() {
                let (gruppo, titolo, descrizione) = if idx == 0 {
                    let g_str = if !parole.is_empty() && !gr_t.is_empty() { testo(lang, gr_t).to_uppercase() } else { String::new() };
                    (g_str, testo(lang, p.titolo), testo(lang, p.descrizione))
                } else {
                    (String::new(), String::new(), String::new())
                };
                carte.push(Carta {
                    chiave: format!("{}:{timer_scheda}:{idx}:{sg}", p.id),
                    gruppo,
                    titolo,
                    descrizione,
                    sottogruppo: testo(lang, sg),
                    voci: lista.into_iter().map(|v| self.imp_voce(v, lang)).collect(),
                    _p: std::marker::PhantomData,
                });
            }
        }
        let stesse = {
            let s = self.imp.borrow();
            s.modello.is_some()
                && s.mostrate.len() == carte.len()
                && s.mostrate.iter().zip(&carte).all(|((id, m, _), c)| id == &c.chiave && m.row_count() == c.voci.len())
        };
        let mut s = self.imp.borrow_mut();
        if stesse {
            for ((_, modello, firme), c) in s.mostrate.iter_mut().zip(&carte) {
                for (i, (voce, firma)) in c.voci.iter().enumerate() {
                    if firme[i] != *firma {
                        modello.set_row_data(i, voce.clone());
                        firme[i] = firma.clone();
                    }
                }
            }
            // titoli, descrizioni e sottogruppi (la lingua)
            if let Some(m) = &s.modello {
                for (i, c) in carte.iter().enumerate() {
                    if let Some(mut riga) = m.row_data(i) {
                        if riga.gruppo != c.gruppo.as_str()
                            || riga.titolo != c.titolo.as_str()
                            || riga.descrizione != c.descrizione.as_str()
                            || riga.sottogruppo != c.sottogruppo.as_str()
                        {
                            riga.gruppo = c.gruppo.as_str().into();
                            riga.titolo = c.titolo.as_str().into();
                            riga.descrizione = c.descrizione.as_str().into();
                            riga.sottogruppo = c.sottogruppo.as_str().into();
                            m.set_row_data(i, riga);
                        }
                    }
                }
            }
        } else {
            s.mostrate.clear();
            let mut pagine_imp = Vec::new();
            for c in carte {
                let (dati, firme): (Vec<VoceImp>, Vec<String>) = c.voci.into_iter().unzip();
                let modello = Rc::new(VecModel::from(dati));
                pagine_imp.push(PaginaImp {
                    id: c.chiave.as_str().into(),
                    gruppo: c.gruppo.into(),
                    titolo: c.titolo.into(),
                    descrizione: c.descrizione.into(),
                    sottogruppo: c.sottogruppo.into(),
                    voci: ModelRc::from(modello.clone()),
                });
                s.mostrate.push((c.chiave, modello, firme));
            }
            let modello = Rc::new(VecModel::from(pagine_imp));
            g.set_pagine(ModelRc::from(modello.clone()));
            s.modello = Some(modello);
        }
        drop(s);

        // temi, testi, stato dello Stackmat e dello sfondo
        let core = self.core.borrow();
        let st = core.settings();
        let scelto = st.str("theme").to_owned();
        let temi: Vec<TemaImp> = TEMI
            .iter()
            .filter(|n| Settings::theme(n).is_some())
            .map(|nome| {
                let c = colori_tema(nome);
                let col = |k: &str| c.get(k).and_then(Value::as_str).and_then(tema::colore).unwrap_or_default();
                TemaImp {
                    id: (*nome).into(),
                    nome: testo(lang, &format!("theme_{nome}")).into(),
                    sfondo: col("bg"),
                    pannello: col("panel"),
                    bordo: col("panel_border"),
                    testo: col("text"),
                    accento: col("accent"),
                    scelto: scelto == *nome,
                }
            })
            .collect();
        g.set_temi(ModelRc::new(VecModel::from(temi)));
        g.set_con_sfondo(!st.str("bg_image").is_empty());
        drop(core);
        g.set_titolo(tr(lang, "settings").into());
        g.set_cerca_testo(tr(lang, "settingsSearch").into());
        g.set_risultati_ricerca(testi::t(lang, "Risultati della ricerca", "Search results").into());
        g.set_nessuna(tr(lang, "settingsNoMatch").into());
        g.set_nessuna_aiuto(testi::t(lang, "Prova con un altro termine o rimuovi il filtro.", "Try a different keyword or clear the search filter.").into());
        g.set_togli_ricerca(tr(lang, "clearSearch").into());
        g.set_ripristina_pagina_testo(tr(lang, "resetPage").into());
        g.set_ripristina_tutto_testo(tr(lang, "resetAll").into());
        g.set_chiudi_testo(tr(lang, "close").into());
        g.set_scegli_immagine(tr(lang, "bgImagePick").into());
        g.set_togli_immagine(tr(lang, "bgImageRemove").into());
        g.set_esporta(tr(lang, "backupExport").into());
        g.set_ripristina_backup(tr(lang, "backupRestoreButton").into());
        g.set_importa(tr(lang, "cstimerImport").into());
        g.set_info_testo(tr(lang, "aboutText").into());
        g.set_info_fonti(format!("{} {}", tr(lang, "aboutSources"), crate::testi::fonti_nativa(lang)).into());
        g.set_legali_titolo(testi::t(lang, "Documenti legali e licenze", "Legal & licenses").into());
        g.set_legali_privacy(testi::t(lang, "Informativa sulla privacy", "Privacy Policy").into());
        g.set_legali_termini(testi::t(lang, "Termini d'uso", "Terms of Use").into());
        g.set_legali_licenze(testi::t(lang, "Licenze open source", "Open-source licenses").into());
        g.set_t_premi(testi::t(lang, "Premi i tasti…", "Press the keys…").into());
        g.set_t_aggiungi_tasti(testi::t(lang, "Aggiungi", "Add").into());
        g.set_t_togli_tasti(testi::t(lang, "Togli", "Remove").into());
        g.set_t_cambia_tasti(testi::t(lang, "Cambia", "Change").into());
        g.set_versione(env!("CARGO_PKG_VERSION").into());
        if scelte.iter().any(|(_, p, _)| p.id == "profile") {
            let bytes = self.core.borrow().profile_image_bytes();
            let foto = bytes.and_then(|b| image::load_from_memory(&b).ok()).map(|img| {
                let img = img.resize_to_fill(76, 76, image::imageops::FilterType::Triangle).to_rgba8();
                let buf = SharedPixelBuffer::<Rgba8Pixel>::clone_from_slice(img.as_raw(), img.width(), img.height());
                Image::from_rgba8(buf)
            });
            let (nome, _) = testi_profilo(&self.core.borrow());
            let iniz: String = nome.split_whitespace().filter_map(|p| p.chars().next()).take(2).collect::<String>().to_uppercase();
            g.set_con_foto_profilo(foto.is_some());
            g.set_foto_profilo(foto.unwrap_or_default());
            g.set_profilo_iniziali(iniz.into());
        }
        self.imp_stato_audio();
        self.account_testi();
        self.aggiornamenti_testi();
    }

    /// Una voce della pagina e la sua firma (cambia quando cambia quello che mostra).
    fn imp_voce(&self, t: &VoceT, lang: Lang) -> (VoceImp, String) {
        let core = self.core.borrow();
        let s = core.settings();
        let valore = &s.get(t.chiave).clone();
        let etichetta = testo(lang, t.etichetta);
        let mut voce = VoceImp { chiave: t.chiave.into(), etichetta: etichetta.as_str().into(), aiuto: testo(lang, t.aiuto).into(), ..Default::default() };
        let opzioni = |ops: &[Opzione], ora: &str| -> Vec<Voce> {
            ops.iter().map(|(id, nome)| Voce { id: (*id).into(), testo: testo(lang, nome).into(), scelta: *id == ora, attiva: true, ..Default::default() }).collect()
        };
        let fs = self.ui.upgrade().map(|ui| ui.global::<Stile>().get_fs_sm()).unwrap_or(12.0);
        let mut firma = format!("{}|{}|{}", t.chiave, lang == Lang::It, valore);
        match t.tipo {
            Tipo::Bool => {
                voce.tipo = "bool".into();
                voce.acceso = valore.as_bool().unwrap_or(false);
            }
            Tipo::Select(ops) | Tipo::Segment(ops) => {
                let ora = come_testo(valore);
                let segmenti = matches!(t.tipo, Tipo::Segment(_));
                voce.tipo = if segmenti { "segment" } else { "select" }.into();
                voce.valore = ops.iter().find(|(id, _)| *id == ora).map(|(_, nome)| testo(lang, nome)).unwrap_or_else(|| ora.clone()).into();
                voce.indice = ops.iter().position(|(id, _)| *id == ora).map_or(-1, |i| i as i32);
                voce.opzioni = ModelRc::new(VecModel::from(opzioni(ops, &ora)));
            }
            Tipo::Number { unita, .. } => {
                voce.tipo = "number".into();
                voce.valore = come_testo(valore).into();
                voce.unita = testo(lang, unita).into();
            }
            Tipo::Range { min, max, passo, unita } | Tipo::Passi { min, max, passo, unita } => {
                voce.tipo = if matches!(t.tipo, Tipo::Passi { .. }) { "passi" } else { "range" }.into();
                voce.numero = valore.as_f64().unwrap_or(min) as f32;
                voce.minimo = min as f32;
                voce.massimo = max as f32;
                voce.passo = passo as f32;
                voce.unita = testo(lang, unita).into();
            }
            Tipo::List => {
                voce.tipo = "list".into();
                let numeri: Vec<usize> = valore.as_array().into_iter().flatten().filter_map(Value::as_u64).map(|n| n as usize).collect();
                let testi: Vec<String> = numeri.iter().map(usize::to_string).collect();
                voce.valore = testi.join(", ").into();
                if t.chiave == "stats_averages" {
                    let preset = [5usize, 12, 25, 50, 100, 200, 500, 1000]
                        .into_iter()
                        .map(|n| Voce {
                            id: n.to_string().into(),
                            testo: format!("ao{n}").into(),
                            scelta: numeri.contains(&n),
                            attiva: true,
                            ..Default::default()
                        })
                        .collect();
                    voce.righe = ModelRc::new(VecModel::from(in_righe(preset, fs, 380.0)));
                }
            }
            Tipo::Kinds => {
                voce.tipo = "kinds".into();
                let scelti: Vec<String> = valore.as_array().into_iter().flatten().map(come_testo).collect();
                let tipi = scelte_kinds(t.chiave, s);
                firma += &format!("|{}", tipi.join(","));
                let voci = tipi
                    .iter()
                    .map(|k| Voce {
                        id: k.as_str().into(),
                        testo: if k == "single" { tr(lang, "single") } else { k.clone() }.into(),
                        scelta: scelti.contains(k),
                        attiva: true,
                        ..Default::default()
                    })
                    .collect();
                voce.righe = ModelRc::new(VecModel::from(in_righe(voci, fs, 400.0)));
            }
            Tipo::Font(fonts) => {
                voce.tipo = "font".into();
                let mut ora = come_testo(valore);
                if t.chiave == "ui_font_family" && (ora.is_empty() || ora == "Segoe UI Variable Text") {
                    ora = "Manrope".to_owned();
                }
                let mut tutti: Vec<&str> = Vec::new();
                for f in std::iter::once(ora.as_str()).chain(fonts.iter().copied()) {
                    if !f.is_empty() && !tutti.contains(&f) {
                        tutti.push(f);
                    }
                }
                voce.valore = ora.as_str().into();
                voce.opzioni = ModelRc::new(VecModel::from(
                    tutti.iter().map(|f| Voce { id: (*f).into(), testo: (*f).into(), scelta: *f == ora, attiva: true, ..Default::default() }).collect::<Vec<_>>(),
                ));
            }
            Tipo::Colors { gruppo, colori } => {
                voce.tipo = "colors".into();
                voce.gruppo = gruppo.into();
                let mappa = s.get(gruppo);
                firma = format!("{}|{}|{}", t.chiave, lang == Lang::It, mappa);
                let campioni: Vec<ColoreImp> = colori
                    .iter()
                    .map(|(id, nome)| {
                        let nome = testo(lang, nome);
                        ColoreImp {
                            id: (*id).into(),
                            parola: parola_lunga(&nome).into(),
                            nome: nome.into(),
                            colore: mappa.get(*id).and_then(Value::as_str).and_then(tema::colore).unwrap_or(slint::Color::from_rgb_u8(0x88, 0x88, 0x88)),
                        }
                    })
                    .collect();
                // `.swatches`: al massimo 460 px, campioni da 58 e spazio 8 → 7 per riga
                let righe: Vec<RigaColori> = campioni.chunks(7).map(|r| RigaColori { colori: ModelRc::new(VecModel::from(r.to_vec())) }).collect();
                voce.colori = ModelRc::new(VecModel::from(righe));
            }
            Tipo::Speciale(cosa) => {
                voce.tipo = cosa.into();
                match cosa {
                    "device" => {
                        drop(core);
                        let dispositivi = self.imp_dispositivi();
                        let ora = come_testo(valore);
                        let mut voci = vec![Voce { id: "".into(), testo: tr(lang, "stackmatDefaultDevice").into(), scelta: ora.is_empty(), attiva: true, ..Default::default() }];
                        for d in dispositivi.iter().chain((!ora.is_empty() && !dispositivi.contains(&ora)).then_some(&ora)) {
                            voci.push(Voce { id: d.as_str().into(), testo: d.as_str().into(), scelta: *d == ora, attiva: true, ..Default::default() });
                        }
                        voce.valore = if ora.is_empty() { tr(lang, "stackmatDefaultDevice") } else { ora.clone() }.into();
                        voce.opzioni = ModelRc::new(VecModel::from(voci));
                        firma += &format!("|{}", dispositivi.join(","));
                        return (voce, firma);
                    }
                    "widgets" => {
                        let scelti: Vec<String> = valore.as_array().into_iter().flatten().map(come_testo).collect();
                        let voci = WIDGETS
                            .iter()
                            .map(|(id, nome)| Voce { id: (*id).into(), testo: testo(lang, nome).into(), scelta: scelti.iter().any(|s| s == id), attiva: true, ..Default::default() })
                            .collect();
                        voce.righe = ModelRc::new(VecModel::from(in_righe(voci, fs, 400.0)));
                    }
                    "profile_photo" => {
                        let ha = core.profile_image_bytes().is_some();
                        let (nome, _) = testi_profilo(&core);
                        firma = format!("{}|{}|{}", lang == Lang::It, ha, nome);
                    }
                    "profile_text" => {
                        let (nome, bio) = testi_profilo(&core);
                        let pag = core.profile_page().ok();
                        let val = match t.chiave {
                            "profile_name" => nome,
                            "profile_bio" => bio,
                            "profile_wca" => pag.as_ref().map(|p| p.wca.clone()).unwrap_or_default(),
                            "profile_main_cube" => pag.as_ref().map(|p| p.main_cube.clone()).unwrap_or_default(),
                            _ => String::new(),
                        };
                        voce.valore = val.as_str().into();
                        firma = format!("{}|{}", lang == Lang::It, val);
                    }
                    "profile_event" => {
                        let pag = core.profile_page().ok();
                        let cur = pag.as_ref().map(|p| p.main_event.as_str()).unwrap_or("");
                        let auto = testi::t(lang, "Più usato (automatico)", "Most used (automatic)").to_owned();
                        let mut voci = vec![Voce { id: "".into(), testo: auto.clone().into(), scelta: cur.is_empty(), attiva: true, ..Default::default() }];
                        if let Some(ref p) = pag {
                            if !p.events.is_empty() {
                                voci.push(Voce { separatore: true, ..Default::default() });
                            }
                            for e in &p.events {
                                voci.push(Voce { id: e.id.as_str().into(), testo: e.name.into(), scelta: e.id == cur, attiva: true, ..Default::default() });
                            }
                        }
                        let val_nome = pag.as_ref().and_then(|p| p.events.iter().find(|e| e.id == cur).map(|e| e.name.to_owned())).unwrap_or(auto);
                        voce.valore = val_nome.as_str().into();
                        voce.opzioni = ModelRc::new(VecModel::from(voci));
                        firma = format!("{}|{}|{}", lang == Lang::It, cur, val_nome);
                    }
                    "puzzle_target" => {
                        let ora = self.imp.borrow().puzzle_colore.clone();
                        let ora = if ora.is_empty() { "cube" } else { ora.as_str() };
                        voce.tipo = "select".into();
                        voce.valore = PUZZLE_COLORI.iter().find(|(id, _)| *id == ora).map(|(_, nome)| testo(lang, nome)).unwrap_or_default().into();
                        voce.opzioni = ModelRc::new(VecModel::from(opzioni(PUZZLE_COLORI, ora)));
                        firma = format!("puzzle_target|{}|{ora}", lang == Lang::It);
                    }
                    "shortcut" => {
                        // le combinazioni come pastiglie (id = posto); `indice` = quante sono
                        let azione = t.chiave.trim_start_matches("shortcuts.");
                        let tutte = s.get("shortcuts");
                        let mie = crate::scorciatoie::di(tutte, azione);
                        firma = format!("{}|{}|{}", t.chiave, lang == Lang::It, mie.join(" "));
                        voce.indice = mie.len() as i32;
                        voce.massimo = la_core::settings::SHORTCUT_MAX as f32;
                        voce.opzioni = ModelRc::new(VecModel::from(
                            mie.iter()
                                .enumerate()
                                .map(|(i, k)| Voce { id: i.to_string().into(), testo: crate::scorciatoie::mostra(lang, k).into(), attiva: true, ..Default::default() })
                                .collect::<Vec<_>>(),
                        ));
                    }
                    "profile_icons" => {
                        let icons = core.profile_page().ok().is_some_and(|p| p.showcase_icons);
                        voce.indice = if icons { 1 } else { 0 };
                        voce.opzioni = ModelRc::new(VecModel::from(vec![
                            Voce { id: "3d".into(), testo: "3D".into(), scelta: !icons, attiva: true, ..Default::default() },
                            Voce { id: "wca".into(), testo: "WCA".into(), scelta: icons, attiva: true, ..Default::default() },
                        ]));
                        firma = format!("{}|{}", lang == Lang::It, icons);
                    }
                    _ => {}
                }
            }
        }
        (voce, firma)
    }

    /// I dispositivi di ingresso audio (letti una volta per apertura: chiederli costa).
    fn imp_dispositivi(&self) -> Vec<String> {
        if let Some(d) = &self.imp.borrow().dispositivi {
            return d.clone();
        }
        let d = la_app::audio::input_devices();
        self.imp.borrow_mut().dispositivi = Some(d.clone());
        d
    }

    /// Il livello del segnale dello Stackmat (solo con la finestra aperta).
    pub(super) fn imp_livello(&self, livello: f32) {
        let Some(ui) = self.ui.upgrade() else { return };
        let g = ui.global::<Imp>();
        if g.get_aperta() {
            g.set_livello(livello);
        }
    }

    /// Lo stato dell'ascolto sotto il livello (`audio_<stato>`).
    pub(super) fn imp_stato_audio(&self) {
        let Some(ui) = self.ui.upgrade() else { return };
        let g = ui.global::<Imp>();
        if !g.get_aperta() {
            return;
        }
        let (codice, dettaglio) = self.ascolto_stato.borrow().clone();
        g.set_vivo(codice == "ok");
        g.set_stato_audio(trf(self.lang.get(), &format!("audio_{codice}"), &[&dettaglio]).into());
        if codice != "ok" && codice != "nosignal" {
            g.set_livello(0.0);
        }
    }

    // -- modifiche ------------------------------------------------------------------------------

    /// Una voce cambiata: `testo` è il valore scritto, l'id scelto o la pastiglia premuta.
    pub fn imp_cambia(&self, chiave: &str, testo_valore: &str) {
        let Some(t) = voce_t(chiave) else { return };
        match t.tipo {
            Tipo::Speciale("puzzle_target") => {
                self.imp.borrow_mut().puzzle_colore = testo_valore.to_owned();
                self.imp_aggiorna();
                return;
            }
            Tipo::Speciale("profile_text" | "profile_event" | "profile_icons") => {
                let esito = match chiave {
                    "profile_name" => {
                        let (_, bio) = testi_profilo(&self.core.borrow());
                        self.core.borrow_mut().set_profile_card(testo_valore, &bio).map(|_| ())
                    }
                    "profile_bio" => {
                        let (nome, _) = testi_profilo(&self.core.borrow());
                        self.core.borrow_mut().set_profile_card(&nome, testo_valore).map(|_| ())
                    }
                    "profile_wca" => self.core.borrow_mut().set_profile_wca(testo_valore),
                    "profile_main_event" => self.core.borrow_mut().set_profile_main_event(testo_valore),
                    "profile_main_cube" => self.core.borrow_mut().set_profile_main_cube(testo_valore),
                    "profile_showcase_icons" => self.core.borrow_mut().set_profile_showcase_icons(testo_valore == "wca"),
                    _ => Ok(()),
                };
                match esito {
                    Ok(()) => {
                        self.profilo_rinfresca();
                        self.imp_aggiorna();
                    }
                    Err(e) => {
                        self.errore(e);
                        self.imp.borrow_mut().mostrate.iter_mut().for_each(|(_, _, f)| f.iter_mut().for_each(String::clear));
                        self.imp_aggiorna();
                    }
                }
                return;
            }
            _ => {}
        }
        let attuale = self.core.borrow().settings().get(chiave).clone();
        let nuovo = match t.tipo {
            Tipo::Bool => Some(Value::Bool(testo_valore == "true")),
            Tipo::Select(_) | Tipo::Segment(_) => Some(valore_scelta(chiave, testo_valore)),
            Tipo::Font(_) | Tipo::Speciale("device") => Some(Value::from(testo_valore)),
            Tipo::Number { min, max, passo, .. } | Tipo::Range { min, max, passo, .. } => {
                testo_valore.trim().replace(',', ".").parse::<f64>().ok().filter(|n| n.is_finite()).map(|n| {
                    let n = ((n.clamp(min, max) - min) / passo).round() * passo + min;
                    numero_json((n * 1000.0).round() / 1000.0)
                })
            }
            Tipo::Passi { min, max, .. } => numero_scritto(testo_valore).map(|n| numero_json(n.clamp(min, max).round())),
            Tipo::List => {
                if let Some(id) = testo_valore.strip_prefix("toggle:") {
                    if let Ok(n) = id.trim().parse::<usize>() {
                        let mut medie = self.core.borrow().settings().averages();
                        if let Some(pos) = medie.iter().position(|&m| m == n) {
                            medie.remove(pos);
                        } else if n >= 3 {
                            medie.push(n);
                            medie.sort_unstable();
                        }
                        Some(Value::from(medie))
                    } else {
                        None
                    }
                } else {
                    let mut numeri: Vec<usize> = testo_valore
                        .split([' ', ',', ';', '\t'])
                        .filter_map(|p| p.trim().parse::<usize>().ok())
                        .filter(|&n| n >= 3)
                        .collect();
                    numeri.sort_unstable();
                    numeri.dedup();
                    Some(Value::from(numeri))
                }
            }
            Tipo::Kinds | Tipo::Speciale("widgets") => {
                let ordine: Vec<String> = match t.tipo {
                    Tipo::Kinds => scelte_kinds(chiave, self.core.borrow().settings()),
                    _ => WIDGETS.iter().map(|(id, _)| (*id).to_owned()).collect(),
                };
                let mut ora: Vec<String> = attuale.as_array().into_iter().flatten().map(come_testo).collect();
                if let Some(i) = ora.iter().position(|k| k == testo_valore) {
                    ora.remove(i);
                } else {
                    ora.push(testo_valore.to_owned());
                }
                Some(Value::from(ordine.into_iter().filter(|k| ora.contains(k)).collect::<Vec<_>>()))
            }
            _ => None,
        };
        match nuovo {
            Some(v) if v != attuale => self.imposta(chiave, v),
            // un numero non valido: il campo torna al valore di prima
            _ => {
                self.imp.borrow_mut().mostrate.iter_mut().for_each(|(_, _, f)| f.iter_mut().for_each(String::clear));
                self.imp_aggiorna();
            }
        }
    }

    pub fn imp_colore(&self, gruppo: &str, chiave: &str, colore: slint::Color) {
        let mut mappa = self.core.borrow().settings().get(gruppo).as_object().cloned().unwrap_or_default();
        let hex = esadecimale(colore);
        if mappa.get(chiave).and_then(Value::as_str) == Some(hex.as_str()) {
            return;
        }
        mappa.insert(chiave.to_owned(), Value::from(hex));
        self.imposta(gruppo, Value::Object(mappa));
    }

    /// Sceglie un tema: i suoi colori sostituiscono quelli attuali (`pickTheme`).
    pub fn imp_tema(&self, nome: &str) {
        if let Some(coppie) = coppie_tema(nome) {
            self.imposta_molte(coppie);
        }
    }

    /// Più impostazioni insieme, con un solo ridisegno (`setSettings`).
    fn imposta_molte(&self, coppie: Vec<(String, Value)>) {
        let mut sessione = None;
        for (k, v) in coppie {
            let esito = self.core.borrow_mut().set_setting(&k, v);
            match esito {
                Ok((_, s)) => sessione = s.or(sessione),
                Err(e) => {
                    self.errore(e);
                    break;
                }
            }
        }
        self.impostazioni();
        if let Some(s) = sessione {
            let scelta = self.righe.scelta.borrow().clone();
            self.sessione(s);
            *self.righe.scelta.borrow_mut() = scelta;
            self.dettaglio();
        }
    }

    /// Riporta ai predefiniti le voci della pagina scelta; i colori tornano quelli del tema.
    pub fn imp_ripristina_pagina(&self) {
        let pagina = self.imp.borrow().pagina.clone();
        let Some(p) = pagine().find(|p| p.id == pagina) else { return };
        let (tema_ora, mut gruppi) = {
            let core = self.core.borrow();
            let s = core.settings();
            let gruppi: Vec<(String, Map<String, Value>)> = ["colors", "puzzle_colors"].iter().map(|g| ((*g).to_owned(), s.get(g).as_object().cloned().unwrap_or_default())).collect();
            (s.str("theme").to_owned(), gruppi)
        };
        let mut coppie: Vec<(String, Value)> = Vec::new();
        let mut toccati: Vec<String> = Vec::new();
        let mut sfondo = false;
        for v in p.voci {
            match (v.tipo, v.chiave) {
                (Tipo::Colors { gruppo, colori }, _) => {
                    let base = if gruppo == "colors" {
                        colori_tema(&tema_ora)
                    } else {
                        Settings::default_of("puzzle_colors").and_then(Value::as_object).cloned().unwrap_or_default()
                    };
                    if let Some((_, mappa)) = gruppi.iter_mut().find(|(g, _)| g == gruppo) {
                        for (k, _) in colori {
                            if let Some(c) = base.get(*k) {
                                mappa.insert((*k).to_owned(), c.clone());
                            }
                        }
                    }
                    if !toccati.iter().any(|g| g == gruppo) {
                        toccati.push(gruppo.to_owned());
                    }
                }
                (_, "theme") => {
                    let predefinito = Settings::default_of("theme").and_then(Value::as_str).unwrap_or("dark").to_owned();
                    coppie.push(("theme".into(), Value::from(predefinito.as_str())));
                    if let Some((_, mappa)) = gruppi.iter_mut().find(|(g, _)| g == "colors") {
                        *mappa = colori_tema(&predefinito);
                    }
                    if !toccati.iter().any(|g| g == "colors") {
                        toccati.push("colors".into());
                    }
                }
                (_, "bg_image") => sfondo = true,
                (Tipo::Speciale("shortcut"), _) => {
                    if !coppie.iter().any(|(k, _)| k == "shortcuts") {
                        if let Some(d) = Settings::default_of("shortcuts") {
                            coppie.push(("shortcuts".to_owned(), d.clone()));
                        }
                    }
                }
                (_, chiave) if chiave != "language" => {
                    if let Some(d) = Settings::default_of(chiave) {
                        coppie.push((chiave.to_owned(), d.clone()));
                    }
                }
                _ => {}
            }
        }
        for (g, mappa) in gruppi {
            if toccati.contains(&g) {
                coppie.push((g, Value::Object(mappa)));
            }
        }
        if sfondo {
            self.imp_sfondo("");
        }
        self.imposta_molte(coppie);
    }

    /// "Ripristina tutto", dopo una conferma.
    pub fn imp_ripristina_tutto(&self) {
        let lang = self.lang.get();
        self.chiedi(
            Domanda { titolo: tr(lang, "resetAll").into(), testo: tr(lang, "resetAsk").into(), conferma: tr(lang, "resetAll").into(), pericolo: true, ..Default::default() },
            Attesa::RipristinaTutto,
        );
    }

    pub(super) fn imp_ripristina_tutto_ok(&self) {
        let esito = self.core.borrow_mut().reset_settings();
        self.prova(esito, |(_, sessione)| {
            self.sfondo_cambiato();
            self.impostazioni();
            self.sessione(sessione);
        });
    }

    // -- file -----------------------------------------------------------------------------------

    pub fn imp_azione(&self, azione: &str) {
        let lang = self.lang.get();
        match azione {
            "bg-togli" => self.imp_sfondo(""),
            "bg-scegli" => self.scegli_file(Scopo::Sfondo, tr(lang, "bgImage"), vec![(tr(lang, "bgImage"), "*.png;*.jpg;*.jpeg;*.webp".into())], None),
            "backup-esporta" => {
                let nome = format!("lookahead-backup-{}.json", chrono::Local::now().format("%Y-%m-%d"));
                self.scegli_file(Scopo::Backup, tr(lang, "backupTitle"), vec![("JSON".into(), "*.json".into())], Some(nome));
            }
            "backup-ripristina" => self.scegli_file(Scopo::Ripristino, tr(lang, "backupRestore"), vec![("JSON".into(), "*.json".into())], None),
            "cstimer" => self.scegli_file(Scopo::CsTimer, tr(lang, "cstimerTitle"), vec![("csTimer".into(), "*.txt;*.json".into())], None),
            "profile-scegli" => self.profilo_scegli_foto(),
            "profile-togli" => {
                let esito = self.core.borrow_mut().set_profile_image("");
                self.prova(esito, |_| {
                    self.profilo_foto();
                    self.imp_aggiorna();
                });
            }
            _ => {}
        }
    }

    /// Apre la scelta del file JSON di backup dal benvenuto del primo avvio.
    pub(super) fn scegli_backup_benvenuto(&self, titolo: String) {
        self.scegli_file(Scopo::RipristinoBenvenuto, titolo, vec![("JSON".into(), "*.json".into())], None);
    }

    /// Apre la finestra dei file di Windows in un thread (il ciclo degli eventi non si ferma);
    /// la scelta torna a [`App::file_scelto`].
    fn scegli_file(&self, scopo: Scopo, titolo: String, filtri: Vec<(String, String)>, salva: Option<String>) {
        if std::mem::replace(&mut self.imp.borrow_mut().file_aperto, true) {
            return;
        }
        let _ = std::thread::Builder::new().name("file".into()).spawn(move || {
            let filtri: Vec<(&str, &str)> = filtri.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect();
            let scelto = sistema::scegli_file(&titolo, &filtri, salva.as_deref());
            sull_app(move |app| {
                app.imp.borrow_mut().file_aperto = false;
                if let Some(p) = scelto {
                    app.file_scelto(scopo, p);
                }
            });
        });
    }

    fn file_scelto(&self, scopo: Scopo, percorso: PathBuf) {
        let lang = self.lang.get();
        match scopo {
            Scopo::Sfondo => match std::fs::read(&percorso) {
                Ok(byte) => {
                    let tipo = match percorso.extension().and_then(|e| e.to_str()).map(str::to_lowercase).as_deref() {
                        Some("png") => "image/png",
                        Some("webp") => "image/webp",
                        _ => "image/jpeg",
                    };
                    let url = format!("data:{tipo};base64,{}", base64::engine::general_purpose::STANDARD.encode(byte));
                    self.imp_sfondo(&url);
                }
                Err(e) => self.errore(e.to_string()),
            },
            Scopo::Backup => {
                let esito = self.core.borrow().export_backup();
                self.prova(esito, |testo| match std::fs::write(&percorso, testo) {
                    Ok(()) => {
                        let fuori = self.core.borrow().backup_left_out();
                        self.avviso(trf(lang, "savedTo", &[&percorso.display().to_string()]) + &lasciate(lang, &fuori), None);
                    }
                    Err(e) => self.errore(e.to_string()),
                });
            }
            Scopo::RipristinoBenvenuto => {
                let esito = std::fs::read_to_string(&percorso).map_err(|e| e.to_string());
                self.benvenuto_file_backup(esito);
            }
            Scopo::Ripristino | Scopo::CsTimer => match std::fs::read_to_string(&percorso) {
                Ok(testo) => {
                    if matches!(scopo, Scopo::Ripristino) {
                        self.chiudi_impostazioni();
                        self.chiedi(
                            Domanda {
                                titolo: tr(lang, "backupRestore").into(),
                                testo: tr(lang, "backupRestoreAsk").into(),
                                conferma: tr(lang, "backupRestoreDo").into(),
                                pericolo: true,
                                ..Default::default()
                            },
                            Attesa::RipristinaBackup(testo),
                        );
                    } else {
                        self.chiudi_impostazioni();
                        self.importa_cstimer(&testo);
                    }
                }
                Err(e) => self.errore(e.to_string()),
            },
        }
    }

    /// Cambia l'immagine di sfondo (data URL); vuoto la toglie.
    fn imp_sfondo(&self, url: &str) {
        let esito = self.core.borrow_mut().set_background_image(url);
        self.prova(esito, |_| {
            self.sfondo_cambiato();
            self.impostazioni();
        });
    }

    /// Rilegge l'immagine di sfondo dopo un cambio (scelta, tolta, ripristino).
    fn sfondo_cambiato(&self) {
        let Some(ui) = self.ui.upgrade() else { return };
        match self.foto() {
            Some(p) => {
                self.con_foto.set(true);
                crate::sfondo::carica(p);
            }
            None => {
                self.con_foto.set(false);
                let d = ui.global::<crate::Dati>();
                d.set_foto(slint::Image::default());
                d.set_vetro(slint::Image::default());
            }
        }
    }

    pub(super) fn ripristina_backup(&self, testo: &str) {
        let lang = self.lang.get();
        let esito = self.core.borrow_mut().restore_backup(testo);
        self.prova(esito, |r| {
            self.ricarica();
            self.avviso(trf(lang, "backupRestored", &[&r.sessions.to_string(), &r.solves.to_string()]) + &lasciate(lang, &r.left_out), None);
        });
    }

    fn importa_cstimer(&self, testo: &str) {
        let lang = self.lang.get();
        let esito = self.core.borrow_mut().import_cstimer(testo);
        match esito {
            Ok(out) => {
                self.ricarica();
                let saltate = if out.skipped.is_empty() { String::new() } else { format!(" · {}", trf(lang, "cstimerSkipped", &[&out.skipped.join(", ")])) };
                let frase = if out.sessions > 0 { trf(lang, "imported", &[&out.sessions.to_string(), &out.solves.to_string()]) } else { tr(lang, "cstimerNothing") };
                self.avviso(frase + &saltate, None);
            }
            Err(_) => self.avviso(tr(lang, "cstimerBad"), None),
        }
    }

    /// Dopo un ripristino o un import: impostazioni, sfondo, sessione ed elenchi da capo.
    pub(super) fn ricarica(&self) {
        self.sfondo_cambiato();
        self.impostazioni();
        let s = self.core.borrow_mut().session_state();
        self.sessione(s);
    }
}

/// Le medie tra cui scegliere: singolo, mo3 e le aoN della tabella; sotto il tempo
/// (`timer_averages`) mo3 e le medie più usate, anche se non stanno nella tabella; per i record
/// raggiungibili (`timer_bpa_records`) mo3 e tutte le medie standard più quelle della tabella.
fn scelte_kinds(chiave: &str, s: &Settings) -> Vec<String> {
    if chiave == "timer_averages" {
        return MEDIE_SOTTO.iter().map(|k| (*k).to_owned()).collect();
    }
    if chiave == "timer_bpa_records" {
        let mut ao: Vec<usize> = MEDIE_SOTTO
            .iter()
            .filter_map(|k| k.strip_prefix("ao").and_then(|n| n.parse::<usize>().ok()))
            .chain(s.averages())
            .collect();
        ao.sort_unstable();
        ao.dedup();
        return std::iter::once("mo3".to_owned()).chain(ao.into_iter().map(|n| format!("ao{n}"))).collect();
    }
    ["single".to_owned(), "mo3".to_owned()].into_iter().chain(s.averages().into_iter().map(|n| format!("ao{n}"))).collect()
}

/// Le medie che si possono mettere sotto il tempo.
const MEDIE_SOTTO: [&str; 9] = ["mo3", "ao5", "ao12", "ao25", "ao50", "ao100", "ao200", "ao500", "ao1000"];

/// " · immagini non incluse: ..." in coda a un avviso (`leftOut`).
fn lasciate(lang: Lang, fuori: &[String]) -> String {
    if fuori.is_empty() { String::new() } else { format!(" · {}", trf(lang, "leftOut", &[&fuori.join(", ")])) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ogni_chiave_della_tabella_esiste_nelle_impostazioni() {
        for p in pagine() {
            for v in p.voci {
                let speciale = matches!(
                    v.tipo,
                    Tipo::Colors { .. }
                        | Tipo::Speciale(
                            "level"
                                | "backup"
                                | "cstimer"
                                | "about"
                                | "account"
                                | "updates"
                                | "profile_photo"
                                | "profile_text"
                                | "profile_event"
                                | "profile_icons"
                                | "puzzle_target"
                                | "shortcut"
                        )
                );
                assert!(speciale || Settings::default_of(v.chiave).is_some(), "{} senza predefinito", v.chiave);
            }
        }
    }

    #[test]
    fn ogni_testo_esiste_in_entrambe_le_lingue() {
        for g in GRUPPI {
            assert!(g.titolo.is_empty() || crate::i18n::esiste(g.titolo) || g.titolo.starts_with("native"), "{}", g.titolo);
            if g.titolo.starts_with("native") {
                assert_ne!(testo(Lang::It, g.titolo), g.titolo);
                assert_ne!(testo(Lang::En, g.titolo), g.titolo);
            }
            for p in g.pagine {
                assert!(
                    (crate::i18n::esiste(p.titolo) || p.titolo.starts_with("native"))
                        && (crate::i18n::esiste(p.descrizione) || p.descrizione.starts_with("native")),
                    "{}",
                    p.id
                );
                for k in [p.titolo, p.descrizione] {
                    if k.starts_with("native") {
                        assert_ne!(testo(Lang::It, k), k);
                        assert_ne!(testo(Lang::En, k), k);
                    }
                }
                for v in p.voci {
                    for k in [v.sottogruppo, v.etichetta, v.aiuto] {
                        assert!(k.is_empty() || crate::i18n::esiste(k) || k.starts_with("native"), "{k}");
                        if k.starts_with("native") {
                            assert_ne!(testo(Lang::It, k), k, "{k} it");
                            assert_ne!(testo(Lang::En, k), k, "{k} en");
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn pagine_e_icone_uniche_e_alias_risolti() {
        let mut ids = std::collections::HashSet::new();
        let mut icone = std::collections::HashSet::new();
        for p in pagine() {
            assert!(ids.insert(p.id), "id duplicato: {}", p.id);
            assert!(icone.insert(p.icona), "icona duplicata: {} su {}", p.icona, p.id);
        }
        assert_eq!(ids.len(), 12);
        assert_eq!(risolvi_pagina("personal"), ("stats", None));
        assert_eq!(risolvi_pagina("display"), ("timer", Some(1)));
        assert_eq!(risolvi_pagina("format"), ("timer", Some(0)));
        assert_eq!(risolvi_pagina("updates"), ("about", None));
        assert_eq!(risolvi_pagina("profile"), ("profile", None));
    }

    /// La pagina delle scorciatoie ha una riga per azione, nell'ordine di `SHORTCUTS`.
    #[test]
    fn una_riga_per_scorciatoia() {
        let p = pagine().find(|p| p.id == "shortcuts").unwrap();
        let chiavi: Vec<&str> = p.voci.iter().map(|v| v.chiave.trim_start_matches("shortcuts.")).collect();
        let azioni: Vec<&str> = crate::scorciatoie::azioni().collect();
        assert_eq!(chiavi, azioni);
        let mut gruppo = "";
        for v in p.voci {
            let azione = v.chiave.trim_start_matches("shortcuts.");
            assert_eq!(v.etichetta, format!("nativeSc_{azione}"));
            assert!(matches!(v.tipo, Tipo::Speciale("shortcut")));
            if !v.sottogruppo.is_empty() {
                gruppo = v.sottogruppo;
            }
            assert_eq!(gruppo, format!("nativeScg_{}", crate::scorciatoie::gruppo(azione)), "{azione}");
        }
    }

    #[test]
    fn il_tema_cambia_solo_tema_e_colori() {
        // anche il tema csTimer, che ha pannelli pieni e niente sfumatura, non tocca "Sfondo e pannelli"
        for nome in ["dark", "graphite", "midnight", "light", "cstimer"] {
            let coppie = coppie_tema(nome).unwrap();
            let chiavi: Vec<&str> = coppie.iter().map(|(k, _)| k.as_str()).collect();
            assert_eq!(chiavi, ["theme", "colors"], "{nome}");
            assert_eq!(coppie[1].1.get("bg"), Settings::theme(nome).unwrap().get("bg"), "{nome}");
        }
        assert!(coppie_tema("nessuno").is_none());
    }

    #[test]
    fn la_scala_si_scrive_anche_con_il_percento() {
        assert_eq!(numero_scritto("125"), Some(125.0));
        assert_eq!(numero_scritto(" 87 % "), Some(87.0));
        assert_eq!(numero_scritto("12,5"), Some(12.5));
        assert_eq!(numero_scritto("tanto"), None);
        assert_eq!(numero_scritto("inf"), None);
        assert!(matches!(voce_t("ui_scale").map(|v| v.tipo), Some(Tipo::Passi { min: 50.0, max: 200.0, passo: 5.0, .. })));
    }

    #[test]
    fn le_scelte_hanno_il_tipo_del_predefinito() {
        assert_eq!(valore_scelta("ui_scale", "125"), Value::from(125));
        assert_eq!(valore_scelta("stackmat_channel", "1"), Value::from(1));
        assert_eq!(valore_scelta("input_method", "manual"), Value::from("manual"));
        assert_eq!(numero_json(0.55), Value::from(0.55));
    }

    #[test]
    fn le_pastiglie_vanno_a_capo() {
        let voci: Vec<Voce> = (0..12).map(|i| Voce { testo: format!("ao{i}00").into(), ..Default::default() }).collect();
        let righe = in_righe(voci, 12.0, 400.0);
        assert!(righe.len() >= 2);
        assert_eq!(righe.iter().map(|r| r.voci.row_count()).sum::<usize>(), 12);
    }

    #[test]
    fn record_bpa_includono_mo3_e_medie_personalizzate_ma_non_il_singolo() {
        let mut s = Settings::default();
        s.set("stats_averages", serde_json::json!([5, 12, 15, 100]));
        let scelte = scelte_kinds("timer_bpa_records", &s);
        assert_eq!(scelte[0], "mo3");
        assert!(!scelte.contains(&"single".to_owned()));
        assert!(scelte.contains(&"ao5".to_owned()));
        assert!(scelte.contains(&"ao15".to_owned()));
        assert!(scelte.contains(&"ao1000".to_owned()));
        // ao15 deve trovarsi ordinato tra ao12 e ao25
        let i12 = scelte.iter().position(|k| k == "ao12").unwrap();
        let i15 = scelte.iter().position(|k| k == "ao15").unwrap();
        let i25 = scelte.iter().position(|k| k == "ao25").unwrap();
        assert!(i12 < i15 && i15 < i25);
    }
}
