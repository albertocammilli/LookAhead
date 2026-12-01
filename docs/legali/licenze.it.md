# Licenze open source e avvisi di terze parti

Look Ahead utilizza codice proprio e componenti di terze parti. Questa pagina raccoglie le
licenze e le attribuzioni delle principali librerie, icone, caratteri e risorse usate dalle app
per Windows e per Android.

## 1. Codice di Look Ahead

- **Look Ahead** — Licenza **MIT**
  ([https://github.com/albertocammilli/LookAhead](https://github.com/albertocammilli/LookAhead)).
- **Nota sugli scrambler derivati da TNoodle:** in `crates/la-scramble`, il risolutore dello
  Square-1 (`square1.rs`, porting di `sq12phase` di Chen Shuang) e la funzione di costo
  ergonomico del 2×2 (`small.rs`) derivano da componenti di **TNoodle** (licenza **GPL-3.0**) e
  sono segnalati nella checklist pre-rilascio per la riscrittura o l'allineamento di licenza.

## 2. Interfaccia desktop (Windows)

- **Slint** (`slint`, `slint-build`) — Licenza **Slint Royalty-Free 2.0** (software desktop
  gratuito/open-source con attribuzione «Made with Slint» e widget `AboutSlint` in
  Impostazioni → Informazioni).
- **Manrope** (carattere tipografico principale dell'interfaccia desktop) — Licenza **SIL Open
  Font License (OFL) 1.1**.
- **Lucide Icons** (tracciati delle icone dell'interfaccia) — Licenza **ISC**.

## 3. Risorse e set di algoritmi

- **cubing/icons** (icone degli eventi WCA) — Licenza **MIT**, Copyright (c) 2015 Devin
  Corr-Robinett (`lookahead/native/LICENSE-icone-wca.txt`).
- **Alg-Trainer** (set di algoritmi COLL, ZBLS, ZBLL, EG-1, EG-2 e PBL) — Licenza **MIT**,
  Copyright (c) 2017–2021 Tao Yu (`lookahead/crates/la-puzzles/assets/algsets/LICENSE-Alg-Trainer.txt`).

## 4. App per Android

- **Jetpack Compose, Material 3, AndroidX Core/Activity/Browser/Lifecycle/Navigation 3** —
  Licenza **Apache 2.0**.
- **Kotlin e `kotlinx.serialization`** — Licenza **Apache 2.0**.
- **Vico (`compose-m3`)** (grafici statistici su Android) — Licenza **Apache 2.0**.
- **JNA (Java Native Access)** (collegamento UniFFI verso il core Rust) — Doppia licenza
  **LGPL-2.1-or-later** oppure **Apache 2.0** (utilizzata secondo i termini **Apache 2.0**).
- **Roboto Flex / Roboto Mono** (caratteri tipografici inclusi nell'app Android) — Licenza
  **SIL Open Font License (OFL) 1.1**.

## 5. Ecosistema Rust (core, archiviazione e sincronizzazione)

Le dipendenze Rust principali utilizzate dai crate `la-*`, `lookahead-native` e `la-mobile`
includono (con licenza **MIT** o **MIT / Apache-2.0**):

- `serde`, `serde_json`, `chrono`, `uuid`, `base64`, `sha2`, `hex`, `getrandom`, `libm`,
  `unicode-normalization` — **MIT / Apache-2.0**
- `rusqlite` (con SQLite integrato nel pubblico dominio) — **MIT**
- `ureq`, `rustls` — **MIT / Apache-2.0**
- `cpal` (ingresso audio Stackmat su desktop) — **Apache-2.0**
- `tiny-skia`, `skrifa`, `image`, `keyring`, `uniffi`, `windows-sys` — **MIT / Apache-2.0**

## 6. Marchi di terze parti

«WCA» e «World Cube Association» sono marchi registrati dei rispettivi titolari e sono citati
esclusivamente per indicare il regolamento ufficiale a cui si ispirano scramble ed eventi. Look
Ahead non è affiliato alla World Cube Association né approvato da essa.

Google e il marchio «Continua con Google» appartengono a Google LLC e sono utilizzati nel flusso
di autenticazione OAuth 2.0 secondo le linee guida del marchio.
