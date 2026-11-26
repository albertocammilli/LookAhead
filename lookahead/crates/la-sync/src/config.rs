//! Configurazione del progetto Supabase e controllo della versione minima dell'app.

/// URL pubblico del progetto Supabase di Look Ahead.
pub const DEFAULT_SUPABASE_URL: &str = "https://brkkqxuhneqplysigwon.supabase.co";
/// Chiave pubblica (publishable / anon): sicura nel client, mai `service_role`.
pub const DEFAULT_SUPABASE_KEY: &str = "sb_publishable_6jaJStpcKfSAJfrESnuA0Q_Ra15LWDT";
/// Versione corrente dell'app (dal workspace Cargo.toml).
pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Clone, Debug)]
pub struct SupabaseConfig {
    pub url: String,
    pub anon_key: String,
    pub app_version: String,
}

impl Default for SupabaseConfig {
    fn default() -> Self {
        let url = std::env::var("LOOKAHEAD_SUPABASE_URL")
            .ok()
            .filter(|v| !v.trim().is_empty())
            .unwrap_or_else(|| DEFAULT_SUPABASE_URL.to_owned());
        let anon_key = std::env::var("LOOKAHEAD_SUPABASE_KEY")
            .ok()
            .filter(|v| !v.trim().is_empty())
            .unwrap_or_else(|| DEFAULT_SUPABASE_KEY.to_owned());
        SupabaseConfig {
            url: url.trim_end_matches('/').to_owned(),
            anon_key: anon_key.trim().to_owned(),
            app_version: APP_VERSION.to_owned(),
        }
    }
}

/// Vero se `current` è più vecchia di `minimum` (confronto semver `a.b.c`).
pub fn version_below(current: &str, minimum: &str) -> bool {
    let parse = |s: &str| -> (u64, u64, u64) {
        let mut parts = s.trim().trim_start_matches('v').split('.').map(|p| {
            p.split(['-', '+']).next().unwrap_or("0").parse::<u64>().unwrap_or(0)
        });
        (parts.next().unwrap_or(0), parts.next().unwrap_or(0), parts.next().unwrap_or(0))
    };
    parse(current) < parse(minimum)
}
