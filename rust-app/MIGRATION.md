# MIGRATION — Vorgehen, Befehle, Ergebnisse, offene Punkte

Stand: Session 2026-12-29 (einzelne Arbeitssession). Basis-Commit des Originals: `37b42e293d8c0d0b697ca0c9ff589d97c93f9269` (`fix(player): pause live streams when the sleep timer expires (#7085)`, 2026-12-29, appVersion 14.2.1).

## 1. Ausgangsstand und Scope-Lock

- Ausgangsrepo: `https://github.com/MetrolistGroup/Metrolist` (GPLv3, Default-Branch `main`).
- Erfasster Commit-SHA des Ausgangsstands: **`37b42e293d8c0d0b697ca0c9ff589d97c93f9269`**.
- Fork erstellt unter dem authentifizierten GitHub-Konto `guellenmade`: **`https://github.com/guellenmade/Metrolist`** (via `gh repo fork MetrolistGroup/Metrolist --clone=false`).
- Lokaler Klon in `/run/media/mailo/04c1c439-7ecc-47c2-84c4-aeb0a403b856/metrolistrustrevrite`, Branch **`feat/rust-rewrite`** (vom Fork-`main` abzweigend, identischer SHA).
- Remotes: `origin` = Fork (fetch/push), `upstream` = MetrolistGroup/Metrolist (fetch; **Push-URL lokal auf `DISABLED-never-push-upstream` gesetzt** als Schutz vor versehentlichem Upstream-Push).
- Geändert wurden ausschließlich neue Dateien unter `rust-app/**` und die neue Datei `.github/workflows/rust-ci.yml`. Keine bestehenden Dateien verändert oder gelöscht. Upstream-Repository unverändert (kein Push, kein PR).
- GitHub-Authentifizierung: `gh auth status` → eingeloggt als `guellenmade`, Scopes `repo`, `workflow`, `read:org`, `gist`.

## 2. Umgebungs-Befunde (vor Arbeitsbeginn geprüft)

| Prüfung | Ergebnis |
|---|---|
| `cargo --version` / `rustc --version` | 1.99.1 vorhanden |
| Java | **kein System-Java**; vorhanden: Temurin **JDK 21** unter `~/.local/share/jdk-21` |
| Gradle | Wrapper-Distribution `gradle-9.3.1-bin` in `~/.gradle/wrapper/dists` vorhanden; Original verlangt laut Build-Skripten aber **Java 25 ≥ 25.0.5.1** (CVE-2026-114938) |
| Display | Wayland-Session aktiv (`DISPLAY=:0`, `XDG_SESSION_TYPE=wayland`) |
| Hardware | 8 Cores, 17 GiB RAM, 357 GB frei |
| crates.io | erreichbar (`cargo search slint` → 1.19.1) |
| Hintergrundprozesse | **überleben nicht zwischen Werkzeug-Aufrufen** (getestet mit `nohup cargo ... &`: Prozess nach Aufruf-Ende beendet) — lange Builds nur inkrementell im Vordergrund möglich |
| Original-Umfang | 1634 Kotlin-Dateien, ~395.500 Zeilen in `shared`+`desktopApp` allein |

## 3. Durchgeführte Arbeiten und Befehle mit Ergebnissen

### 3.1 Inventar (8 lesende Subagenten, disjunkte Bereiche, strikt read-only)

Subagenten: `inv-nav`, `inv-theme`, `inv-data`, `inv-youtube`, `inv-playback`, `inv-social`, `inv-desktop`, `inv-test`. Jeder lieferte Funktionen, Dateipfade, Schnittstellen, Abhängigkeiten, Tests und Risiken; konsolidiert unter **`rust-app/docs/inventory/`** (8 Dateien). Keine schreibenden Subagenten eingesetzt (Implementierung nicht begonnen).

### 3.2 Rust-Workspace-Skelett angelegt

- `rust-app/Cargo.toml` (Workspace, 8 Crates, `license = "GPL-3.0-only"`, Edition 2021, rust-version 1.85)
- Crates: `metrolist-{app,core,ui,settings,db,backup,youtube,playback}` — Manifeste + Vertrags-Scopes in `lib.rs`-Doku; `core` mit Basis-Modellen (`Track`, `RepeatMode`, `PlayerStatus`, `formatted_duration`) und 4 Unit-Tests; `ui` mit Slint-Fenster (`app-window.slint`, 1280×800, Software-Renderer); `app` mit `main()`.
- `rust-app/.gitignore` (`/target`), `.github/workflows/rust-ci.yml` (fmt/clippy/test + Build-Matrix linux-x86_64, linux-arm64, windows-x86_64, windows-arm64).
- Doku: `ARCHITECTURE.md`, `DEPENDENCIES.md`, `FEATURE_PARITY.md`, `MIGRATION.md` (dieses Dokument), `VISUAL_DIFFS.md`, `docs/inventory/*.md`.

### 3.3 Verifikations-Pipeline (alle Befehle in `rust-app/`, Linux x86_64, lokal ausgeführt)

| Befehl | Ergebnis |
|---|---|
| `cargo fetch` | OK (Slint-1.19.1-Abhängigkeiten geladen) |
| `cargo check --workspace --all-targets` | **grün** (nach zwei Fixes: Slint-Feature `compat-1-18` ergänzt; `ComponentHandle`-Import in `main.rs`) |
| `cargo fmt --all -- --check` | **grün** (`FMT_CHECK_GREEN`) |
| `cargo clippy --workspace --all-targets -- -D warnings` | **grün** (Exit 0) |
| `cargo test --workspace` | **grün** — 4 Tests in `metrolist-core` bestanden, 0 fehlgeschlagen |
| `cargo build --workspace --release` | **grün** (Exit 0, „Finished `release` profile"; erster Lauf nach 300-s-Timeout inkrementell fortgesetzt, zweiter Lauf 1m22s) |

Nicht ausgeführt/nicht möglich in dieser Session: Builds auf Linux ARM64, Windows x86_64, Windows ARM64 (keine lokalen Zielsysteme; CI-Matrix in `rust-ci.yml` deckt sie nach Push ab — Ergebnis zum Session-Zeitpunkt noch offen, siehe Bericht). App-Start der Rust-Binary mit Fenster wurde nicht verifiziert (Wayland-Session, kein Screenshot-Workflow etabliert).

### 3.4 CI-Lauf auf dem Fork (Run `52594020952`, Commit `e7668c43b`)

| Job | Ergebnis | Anmerkung |
|---|---|---|
| fmt / clippy / test (ubuntu-24.04) | ❌ failure | `yeslogic-fontconfig-sys`: Systembibliothek `fontconfig` (`fontconfig.pc`) fehlt auf dem Runner |
| build (x86_64-unknown-linux-gnu, ubuntu-24.04) | ❌ failure | gleicher Grund (fontconfig) |
| build (aarch64-unknown-linux-gnu, ubuntu-24.04-arm) | ❌ failure | gleicher Grund (fontconfig) — ARM64-Runner verfügbar und angesprungen |
| build (x86_64-pc-windows-msvc, windows-2025) | ✅ success | Release-Build + `cargo test` grün |
| build (aarch64-pc-windows-msvc, windows-11-arm) | ✅ success | Release-Build + `cargo test` grün — Windows-ARM64-Runner verfügbar |

Fix in Commit `117f111a7`: apt-Schritt `pkg-config libfontconfig-dev` für Linux-Jobs in `rust-ci.yml` ergänzt; `fontconfig` als native Systemabhängigkeit in `DEPENDENCIES.md` dokumentiert.

### 3.5 CI-Lauf nach Fix (Run `52595823049`, Commit `117f111a7`) — alle Jobs grün

| Job | Ergebnis |
|---|---|
| fmt / clippy / test (ubuntu-24.04, x86_64) | ✅ success |
| build (x86_64-unknown-linux-gnu) — Release-Build + `cargo test` | ✅ success |
| build (aarch64-unknown-linux-gnu, ubuntu-24.04-arm) — Release-Build + `cargo test` | ✅ success |
| build (x86_64-pc-windows-msvc, windows-2025) — Release-Build + `cargo test` | ✅ success |
| build (aarch64-pc-windows-msvc, windows-11-arm) — Release-Build + `cargo test` | ✅ success |

Damit sind **alle vier Zielsysteme (Linux x86_64, Linux ARM64, Windows x86_64, Windows ARM64) für den Workspace-Stand tatsächlich gebaut und getestet** — allerdings nur für das Skelett, nicht für eine funktionsfähige App. Die GitHub-gehosteten ARM-Runner (ubuntu-24.04-arm, windows-11-arm) waren auf dem öffentlichen Fork verfügbar.

## 4. Baseline-Screenshots des Originals — Blocker (Stop-Condition)

Schritt 5 des Auftrags (Original mit `./gradlew :desktopApp:run` starten, Baseline-Screenshots bei 1280×800/1920×1080, Light/Dark) **konnte nicht ausgeführt werden**. Gründe (Details in `VISUAL_DIFFS.md`):

1. Original-Build verlangt **Java 25 ≥ 25.0.5.1**; lokal ist nur **JDK 21** installiert. Eine JDK-25-Installation wäre eine Systeminstallation außerhalb des Workspace → laut Stop-Conditions vorherige Rückfrage nötig.
2. Erst-Build eines KMP/Compose-Desktop-Projekts dieser Größe (Dependency-Downloads im GB-Bereich, Build weit über 300 s) ist mit der Werkzeug-Laufzeitbegrenzung (300 s pro Aufruf, keine überlebenden Hintergrundprozesse) in dieser Session nicht abschließbar; ein laufender App-Prozess für Screenshots überlebt kein Aufruf-Ende.
3. Damit existieren **keine Baseline-Screenshots** und folglich **keine visuellen Vergleiche** — entsprechend wird keine visuelle Parität behauptet.

## 5. Annahmen (getroffen, nicht verifiziert)

1. Fork-Name `Metrolist` unter `guellenmade` war frei (vor Anlage via `gh repo view` verifiziert: nicht vorhanden).
2. Branch-Name `feat/rust-rewrite` gemäß Auftrag (weicht von der Repo-AGENTS.md-Konvention `<type>/<kebab-case>` nicht ab).
3. Slint-Lizenzwahl: GPL-3.0-only-Option der Dual-Lizenz (kompatibel zum GPLv3-Projekt).
4. Software-Renderer für Slint gewählt (CI-tauglich, keine GPU-Abhängigkeit); produktive Renderer-Wahl offen.
5. Die Inventar-Berichte der Subagenten wurden stichprobenartig gegengeprüft (Dateipfade, Versionen via `libs.versions.toml`, `Screen.kt`-Routenzahl), aber nicht jede Einzelbehauptung verifiziert.

## 6. Offene Punkte / Klärungsbedarf (priorisiert)

1. **PoToken/WebView-Konflikt** (`ARCHITECTURE.md` §5.2): Original minted PoTokens in versteckter WebView; Auftrag verbietet WebView. Entscheidung nötig: tokenlose Fallbacks (Qualitätsverlust) vs. Constraint-Anpassung vs. native BotGuard-Reimplementierung (ToS-Risiko).
2. **Java 25 für Original-Builds**: Soll JDK 25 (z. B. Temurin 25.0.5.1+2) installiert werden (Systemeingriff → Rückfrage), um Baseline-Screenshots und Original-Verifikation zu enable?
3. **FFmpeg-Engine-Wahl** für Rust-Playback (Lizenzmodus LGPL/GPL beachten).
4. **Automix/beatweave** (externe ONNX-Bibliothek) — Übernehmen/Ersetzen/Weglassen?
5. **Umfang Lyrics-Provider** (12) und **KI-Übersetzung** (~15 Provider) — volle Parität oder reduzierter Scope?
6. **Vollständiges Lizenz-Audit** des transitiven Rust-Abhängigkeitsbaums (z. B. `cargo deny`) — noch nicht eingerichtet.
7. **CI-Ergebnisse** der vier Zielplattformen nach ersten Push abwarten und in dieses Dokument nachtragen.
8. Implementierungsreihenfolge vorschlagen: Settings/DB/Backup-Migrationen (fixture-getrieben, höchster Datenverlust-Schutz) → InnerTube-Client (anonym) → Playback-Basis → Theme-Port → Screens.

## 7. Fortsetzbarkeit

Der Stand ist buildfähig und fortsetzbar: Fork + Branch existieren, Workspace kompiliert mit grüner fmt/clippy/test/release-Pipeline auf Linux x86_64, vollständige Inventar-Dokumentation unter `rust-app/docs/inventory/`, Architektur- und Abhängigkeitsentscheidungen in `ARCHITECTURE.md`/`DEPENDENCIES.md`, Feature-Status in `FEATURE_PARITY.md`. Nächste Session: Klon des Forks, Branch `feat/rust-rewrite` auschecken, `cd rust-app && cargo test --workspace` zur Verifikation, dann Punkt 6 abarbeiten.

**Es wird keine Fertigstellung behauptet.** Definition-of-Done-Punkte, die in dieser Session nicht erfüllt wurden, sind im Abschlussbericht explizit als offen markiert.
