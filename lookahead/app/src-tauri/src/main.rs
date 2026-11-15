// Niente finestra della console su Windows nella versione di rilascio: non togliere.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    lookahead_app_lib::run()
}
