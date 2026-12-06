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

/// Vero se `current` è più vecchia di `minimum` (confronto semver `a.b.c[-pre][+build]`).
/// Le versioni di pre-rilascio precedono la corrispondente versione stabile (`0.2.0-beta.1 < 0.2.0`).
///
/// I numeri si confrontano tutti, quanti che siano: un tag con quattro numeri (`0.2.5.1`) è più
/// nuovo di `0.2.5`. Fino alla 0.2.5 se ne leggevano solo tre e la v0.2.5.1 non veniva proposta.
/// I numeri mancanti valgono zero (`0.2` = `0.2.0` = `0.2.0.0`).
pub fn version_below(current: &str, minimum: &str) -> bool {
    cmp_semver(current, minimum).is_lt()
}

fn parse_semver(s: &str) -> (Vec<u64>, Option<&str>) {
    let trimmed = s.trim();
    let no_v = trimmed
        .strip_prefix('v')
        .or_else(|| trimmed.strip_prefix('V'))
        .unwrap_or(trimmed);
    let without_build = no_v.split('+').next().unwrap_or("");
    let (core_str, pre) = match without_build.split_once('-') {
        Some((c, p)) if !p.is_empty() => (c, Some(p)),
        Some((c, _)) => (c, None),
        None => (without_build, None),
    };
    let mut core: Vec<u64> = core_str.split('.').map(|p| p.parse::<u64>().unwrap_or(0)).collect();
    // senza gli zeri in fondo il confronto tra elenchi tratta i numeri mancanti come zeri
    while core.last() == Some(&0) {
        core.pop();
    }
    (core, pre)
}

fn cmp_semver(a: &str, b: &str) -> std::cmp::Ordering {
    use std::cmp::Ordering;

    let (a_core, a_pre) = parse_semver(a);
    let (b_core, b_pre) = parse_semver(b);
    match a_core.cmp(&b_core) {
        Ordering::Equal => {}
        ord => return ord,
    }
    match (a_pre, b_pre) {
        (None, None) => Ordering::Equal,
        (Some(_), None) => Ordering::Less,
        (None, Some(_)) => Ordering::Greater,
        (Some(ap), Some(bp)) => {
            let mut ai = ap.split('.');
            let mut bi = bp.split('.');
            loop {
                match (ai.next(), bi.next()) {
                    (None, None) => return Ordering::Equal,
                    (None, Some(_)) => return Ordering::Less,
                    (Some(_), None) => return Ordering::Greater,
                    (Some(x), Some(y)) => {
                        let ord = match (x.parse::<u64>(), y.parse::<u64>()) {
                            (Ok(nx), Ok(ny)) => nx.cmp(&ny),
                            (Ok(_), Err(_)) => Ordering::Less,
                            (Err(_), Ok(_)) => Ordering::Greater,
                            (Err(_), Err(_)) => x.cmp(y),
                        };
                        if ord != Ordering::Equal {
                            return ord;
                        }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn confronto_semver_con_prerilasci() {
        assert!(version_below("0.2.0-beta.1", "0.2.0"));
        assert!(!version_below("0.2.0", "0.2.0-beta.1"));
        assert!(!version_below("0.2.0-beta.1", "0.1.9"));
        assert!(version_below("0.1.9", "0.2.0-beta.1"));
        assert!(version_below("0.2.0-alpha.1", "0.2.0-beta.1"));
        assert!(version_below("0.2.0-beta.2", "0.2.0-beta.10"));
        assert!(!version_below("0.2.0-beta.10", "0.2.0-beta.2"));
        assert!(version_below("0.2.0-alpha", "0.2.0-alpha.1"));
        assert!(!version_below("0.2.0-beta.1", "0.2.0-beta.1"));
        assert!(!version_below("v0.2.0+build.1", "0.2.0+build.2"));
        assert!(version_below("v0.2.0-rc.1+abc", "v0.2.0"));
    }

    #[test]
    fn confronto_con_quattro_numeri() {
        // la v0.2.5.1 non veniva proposta a chi aveva la 0.2.5: il quarto numero si perdeva
        assert!(version_below("0.2.5", "0.2.5.1"));
        assert!(!version_below("0.2.5.1", "0.2.5"));
        assert!(version_below("0.2.5.1", "0.2.5.2"));
        assert!(version_below("0.2.5.9", "0.2.5.10"));
        assert!(version_below("0.2.5.1", "0.2.6"));
        assert!(!version_below("0.2.6", "0.2.5.1"));
        assert!(version_below("0.2.5.1-beta.1", "0.2.5.1"));
        // i numeri mancanti valgono zero
        assert!(!version_below("0.2.5", "0.2.5.0"));
        assert!(!version_below("0.2.5.0", "0.2.5"));
        assert!(!version_below("0.2", "0.2.0"));
        assert!(version_below("0.2", "0.2.0.1"));
        assert!(!version_below("0.0.0", "0"));
    }
}
