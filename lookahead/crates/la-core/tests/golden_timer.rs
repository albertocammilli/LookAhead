//! La macchina a stati del timer contro quella dell'app Python (`golden/timer.json`): gli
//! stessi passi agli stessi istanti devono dare gli stessi eventi, nello stesso ordine.

use la_core::timer::{self, Method, Timer, TimerConfig, TimerEvent, TimerState, UpdateMode};
use la_stackmat::StackmatState;
use serde::Deserialize;
use serde_json::{Value, json};

#[derive(Deserialize)]
struct Golden {
    constants: Constants,
    scenarios: Vec<Scenario>,
}

#[derive(Deserialize)]
struct Constants {
    inspection: f64,
    inspection_dnf: f64,
    grace: f64,
    start_ms: i64,
    slack_ms: i64,
    back_ms: i64,
    timing: Vec<String>,
}

#[derive(Deserialize)]
struct Scenario {
    name: String,
    config: Vec<Value>,
    steps: Vec<Step>,
}

#[derive(Deserialize)]
struct Step {
    t: f64,
    op: String,
    args: Vec<Value>,
    result: Option<bool>,
    events: Vec<Value>,
    state: String,
    ignore: bool,
}

fn golden() -> Golden {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../golden/timer.json");
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

/// Impostazioni nell'ordine di `TimerController.configure` dell'app Python.
fn config(args: &[Value]) -> TimerConfig {
    TimerConfig {
        method: Method::from_name(args[0].as_str().unwrap()),
        hold_time: args[1].as_f64().unwrap(),
        stop_any_key: args[2] == "any",
        update_mode: UpdateMode::from_name(args[3].as_str().unwrap()),
        millis: args[4].as_bool().unwrap(),
        inspection: args[5].as_bool().unwrap(),
        sep: args[6].as_str().unwrap().to_owned(),
    }
}

fn event_row(e: &TimerEvent) -> Value {
    match e {
        TimerEvent::Display { text, tone } => json!(["display", text, tone.as_str()]),
        TimerEvent::Finished { raw, penalty } => json!(["finished", raw, penalty.code()]),
        TimerEvent::Started => json!(["started"]),
        TimerEvent::State(st) => json!(["state", st.as_str()]),
        TimerEvent::Alert(sec) => json!(["alert", sec]),
        TimerEvent::InspectionDone(penalty) => json!(["inspection_done", penalty.code()]),
        TimerEvent::StackmatLost => json!(["lost"]),
        TimerEvent::StackmatRejected(ms) => json!(["rejected", ms]),
    }
}

#[test]
fn stessi_eventi_dell_app_python() {
    let g = golden();
    let (mut steps, mut events, mut finished) = (0, 0, 0);
    for sc in &g.scenarios {
        let mut t = Timer::new(config(&sc.config));
        assert!(t.take_events().is_empty());
        for (i, step) in sc.steps.iter().enumerate() {
            let what = format!("{}, passo {i} ({} a {})", sc.name, step.op, step.t);
            let key = |n: usize| (step.args[n].as_u64().unwrap() as u32, step.args[n + 1].as_bool().unwrap());
            let result = match step.op.as_str() {
                "press" => Some(t.key_press(key(0).0, key(0).1, step.t)),
                "release" => Some(t.key_release(key(0).0, key(0).1, step.t)),
                "cancel" => Some(t.cancel()),
                "gone" => Some(t.stackmat_gone(step.t)),
                "tick" => {
                    t.tick(step.t);
                    None
                }
                "release_keys" => {
                    t.release_keys(step.t);
                    None
                }
                "idle_text" => {
                    t.set_idle_text(step.args[0].as_str().unwrap());
                    None
                }
                "configure" => {
                    t.configure(config(&step.args));
                    None
                }
                "sm" => {
                    let head = step.args[2].as_str().unwrap().chars().next().unwrap();
                    t.stackmat_state(
                        StackmatState {
                            on: step.args[0].as_bool().unwrap(),
                            time_ms: step.args[1].as_u64().unwrap() as u32,
                            head,
                            running: head == ' ',
                            green: head == 'A',
                            left: "LAC".contains(head),
                            right: "RAC".contains(head),
                            stamp: step.args[3].as_f64().unwrap(),
                            ..StackmatState::default()
                        },
                        step.t,
                    );
                    None
                }
                other => panic!("passo sconosciuto: {other}"),
            };
            assert_eq!(result, step.result, "risultato, {what}");
            let got: Vec<Value> = t.take_events().iter().map(event_row).collect();
            assert_eq!(got, step.events, "eventi, {what}");
            assert_eq!(t.state().as_str(), step.state, "stato, {what}");
            assert_eq!(t.ignoring_stackmat(), step.ignore, "solve annullata, {what}");
            steps += 1;
            events += got.len();
            finished += got.iter().filter(|e| e[0] == "finished").count();
        }
    }
    assert!(g.scenarios.len() >= 100 && steps >= 9000 && events >= 4000 && finished >= 100, "{steps} passi, {events} eventi, {finished} solve");
}

#[test]
fn costanti_e_stati() {
    let c = golden().constants;
    assert_eq!((timer::INSPECTION_S, timer::INSPECTION_DNF_S, timer::STACKMAT_GRACE_S), (c.inspection, c.inspection_dnf, c.grace));
    assert_eq!((timer::SM_START_MS, timer::SM_SLACK_MS, timer::SM_BACK_MS), (c.start_ms, c.slack_ms, c.back_ms));
    let all = [
        TimerState::Idle,
        TimerState::Hold,
        TimerState::Ready,
        TimerState::Running,
        TimerState::Stopped,
        TimerState::InspectPending,
        TimerState::Inspect,
        TimerState::InspectHold,
        TimerState::InspectReady,
    ];
    let mut timing: Vec<&str> = all.iter().filter(|s| s.is_timing()).map(|s| s.as_str()).collect();
    timing.sort_unstable();
    assert_eq!(timing, c.timing);
    // il tick serve dove l'app Python teneva acceso il suo: corsa, preparazione, ispezione
    let ticking: Vec<&str> = all.iter().filter(|s| s.needs_tick()).map(|s| s.as_str()).collect();
    assert_eq!(ticking, ["hold", "running", "inspect", "insp_hold", "insp_ready"]);
    assert_eq!(Timer::default().method(), Method::Space);
    assert_eq!(Timer::default().config(), &TimerConfig::default());
}
