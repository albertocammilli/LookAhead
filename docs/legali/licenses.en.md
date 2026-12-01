# Open Source Licenses and Third-Party Notices

Look Ahead uses original code together with third-party libraries and assets. This document lists
the licenses and attributions for the main libraries, icons, fonts and resources used by the
Windows and Android apps. If this English text and the [Italian version](licenze.it.md) differ,
the Italian version prevails.

## 1. Look Ahead source code

- **Look Ahead** — **MIT** License
  ([https://github.com/albertocammilli/LookAhead](https://github.com/albertocammilli/LookAhead)).
- **Note on TNoodle-derived scramblers:** in `crates/la-scramble`, the Square-1 solver
  (`square1.rs`, a port of `sq12phase` by Chen Shuang) and the 2×2 ergonomic cost function
  (`small.rs`) originate from **TNoodle** (**GPL-3.0** license) and are tracked on the
  pre-release checklist for clean-room rewrite or license alignment.

## 2. Desktop UI (Windows)

- **Slint** (`slint`, `slint-build`) — **Slint Royalty-Free 2.0** License (free/open-source
  desktop software with "Made with Slint" attribution and the `AboutSlint` widget in Settings →
  About).
- **Manrope** (primary desktop UI typeface) — **SIL Open Font License (OFL) 1.1**.
- **Lucide Icons** (UI icon paths) — **ISC** License.

## 3. Cubing assets and algorithm sets

- **cubing/icons** (WCA event icons) — **MIT** License, Copyright (c) 2015 Devin Corr-Robinett
  (`lookahead/native/LICENSE-icone-wca.txt`).
- **Alg-Trainer** (COLL, ZBLS, ZBLL, EG-1, EG-2 and PBL algorithm sets) — **MIT** License,
  Copyright (c) 2017–2021 Tao Yu (`lookahead/crates/la-puzzles/assets/algsets/LICENSE-Alg-Trainer.txt`).

## 4. Android app

- **Jetpack Compose, Material 3, AndroidX Core/Activity/Browser/Lifecycle/Navigation 3** —
  **Apache 2.0** License.
- **Kotlin and `kotlinx.serialization`** — **Apache 2.0** License.
- **Vico (`compose-m3`)** (statistics charts on Android) — **Apache 2.0** License.
- **JNA (Java Native Access)** (UniFFI bridge to the Rust core) — Dual-licensed under
  **LGPL-2.1-or-later** or **Apache 2.0** (used under **Apache 2.0**).
- **Roboto Flex / Roboto Mono** (typefaces bundled in the Android app) — **SIL Open Font License
  (OFL) 1.1**.

## 5. Rust ecosystem (core, storage and sync)

Core Rust dependencies used across `la-*`, `lookahead-native` and `la-mobile` include (licensed
under **MIT** or **MIT / Apache-2.0**):

- `serde`, `serde_json`, `chrono`, `uuid`, `base64`, `sha2`, `hex`, `getrandom`, `libm`,
  `unicode-normalization` — **MIT / Apache-2.0**
- `rusqlite` (with bundled SQLite in the public domain) — **MIT**
- `ureq`, `rustls` — **MIT / Apache-2.0**
- `cpal` (Stackmat audio input on desktop) — **Apache-2.0**
- `tiny-skia`, `skrifa`, `image`, `keyring`, `uniffi`, `windows-sys` — **MIT / Apache-2.0**

## 6. Third-party trademarks

"WCA" and "World Cube Association" are trademarks of their respective owners and are used
solely to refer to the official regulations that scrambles and events follow. Look Ahead is
not affiliated with or endorsed by the World Cube Association.

Google and the "Continue with Google" badge belong to Google LLC and are used in the OAuth 2.0
sign-in flow under Google's branding guidelines.
