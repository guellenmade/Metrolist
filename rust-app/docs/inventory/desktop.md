# Inventar: Desktop-App, Packaging, CI

Read-only-Subagenten-Bericht (inv-desktop), Basis-Commit `37b42e293d8c0d0b697ca0c9ff589d97c93f9269`.
Bereich: `desktopApp/` komplett, `packaging/`, `aur/`, `flatpak/`, `.github/workflows/`, `Makefile`, `README.md`, `docs/`.

## Entry & Lifecycle

- `Main.kt` (`com.metrolist.desktop.MainKt`): main(args) → Wayland-Failure/Crash-Recovery-Args, X11-Threading, Windows-Proxy, **Single-Instance-Lock**, `applyPendingRestore` **VOR** DB-Zugriff, URL-Handler, Onboarding-Erkennung, `--minimized`, Locale, Koin `startKoin` (coreModule/sharedModule/composeStateModule), `desktopApplication`-Fenster. Shutdown: bounded Timeouts (UI 500ms, BG 5000ms), SIGTERM/SIGINT-Hooks, Release-Reihenfolge (DiscordRpc, PlayerState, Tray, SongCache, DownloadManager, SystemMediaManager, TaskbarProgress, Sentry, stopKoin, flushDesktopSettings, SingleInstance.release).

## Native Integrationen

- **Tray**: `ComposeTrayManager` (Nucleus `dev.nucleusframework.tray` **3.0.9** auf Linux/Win, Compose-Tray macOS); Menue: Track-Info, Play/Pause/Next/Prev, Fenster, Miniplayer, Settings, Beenden; `--minimized`/`startHidden()`.
- **MPRIS**: `SystemMediaManager` via Nucleus media-control, dbusName **`org.mpris.MediaPlayer2.metrolist`**; Events Play/Pause/Stop/Next/Prev/Seek/SetPosition/SetVolume/OpenUri/Raise/Quit; Windows: **SMTC** via gleiche Lib.
- **Single Instance**: FileLock `$XDG_STATE_HOME/metrolist/metrolist.lock`; 2. Instanz schreibt `metrolist.restore-*.ready` (atomic move), 1. konsumiert via WatchService → Fenster zeigen + URL-Payload.
- **Shortcuts**: app-weiter AWT-KeyEventDispatcher (**KEIN OS-globaler Hotkey**); physische Key-Position nur bei aktivem Fenster (Windows SetWindowsHookEx, macOS CGEventTap, Linux XRecord/libXtst nur X11). Media-Keys via MPRIS/SMTC.
- **Miniplayer**: eigenes Fenster `alwaysOnTop` + **Hyprland-Pinning** (`pinHyprlandMiniplayer`, Setting `pinMiniplayerOnHyprland`).
- **Auto-Start: NICHT vorhanden.** URL-Schemes `metrolist://` und `metrolist-auth://` registriert (Win `HKCU\Software\Classes`, Linux x-scheme-handler, macOS CFBundleURLTypes).
- **Fenster**: Custom Caption Frames (Windows User32-JNA `SkiaLayerWindowProcedure`, Linux CSD), Wayland via Nucleus/Tao + XWayland-Fallback-Relaunch, `WaylandScale` (fraktionale Skalierung), Taskbar-Progress (Nucleus), Windows App Identity/AUMID.
- **WebView**: `DesktopBrowser` (wry X11/Win/macOS; **WebKitGTK 4.1** natives Wayland via JNA); Windows-Login via externer Helper `metro-wv2-helper` (.NET WebView2, als exe gebuendelt); PO-Token-WebViews (`DesktopPageBoundTokenRuntime`, `WindowsTokenWebView`).
- **Crash-Recovery**: DesktopCrashRecovery/Windows, WaylandFailure, JvmErrorFile.

## Pfade (verifiziert via Call-Sites + docs/desktop.md)

- **XDG-Style ueberall** (NICHT `%LOCALAPPDATA%`): Settings `$XDG_CONFIG_HOME/metrolist/settings.properties`; DB `$XDG_DATA_HOME/metrolist/metrolist.db`; Downloads `$XDG_DATA_HOME/metrolist/downloads`; Song-Cache `$XDG_CACHE_HOME/metrolist`; Logs `$XDG_STATE_HOME/metrolist/logs/app.log`; Lock `$XDG_STATE_HOME/metrolist/metrolist.lock`; Crashes `$XDG_DATA_HOME/metrolist/crashes`; Auto-Backups `$XDG_DATA_HOME/metrolist/automatic-backups`. Windows-Defaults laut docs: `%USERPROFILE%\.config\...` usw.
- **Ausnahmen mit `%LOCALAPPDATA%/Metrolist`** (Grossbuchstabe!): WebView2/PO-Token-Profil, Browser-Cookie-Lesen, Animated-Artwork-Cache-Fallback, JVM-CDS-Cache.
- **Portable Mode**: `portable.txt` neben Launcher → `.metrolist/{data,cache,state,config}`; `PortableMode.rebase` mappt absolute Pfade.

## Backup (`desktopApp/.../backup/`)

- `DesktopBackupRestoreManager`: `backup(destination)` = ZIP (Manifest, PortableSettings, DB-Snapshot, Limits `BackupArchiveLimits`); `stageRestore` → `$XDG_STATE_HOME/metrolist/pending-restore` (portable: `metrolist/portable-<id>/pending-restore`), Validierung, WAL-Checkpoint, Legacy-Konvertierung, `"ready"`-Marker; `applyPendingRestore` in Main VOR Settings/DB, **Credential-Rollback via `credential-rollback.json`**; `stageRestoreAndRestart`/`restart` via `DesktopRelaunch`.
- `PrivateBackupFile`: Owner-only (POSIX rw------- / Windows-ACL). `DesktopAutomaticBackupScheduler`: Ziel `automatic-backups/metrolist-backup-<ts>.zip`, Frequenz DAILY/WEEKLY/MONTHLY, Retry 5 min, **prune max 10 ZIPs**.
- Tests: DesktopBackupRestoreManagerTest, LegacyBackupSqlTest; Fixture `desktopApp/src/jvmTest/resources/backup/android-v1.sql` (Legacy-Schema user_version=1).

## Update (`DesktopUpdateManager`)

- GitHub Releases API `repos/MetrolistGroup/Metrolist/releases?per_page=50`; Cache `cachedUpdateReleasesJson`; Check alle 60 min.
- **In-App-Installation NUR Windows**: Registry `HKCU\Software\Metrolist\Desktop` (InstallLocation/Version) + `manager/install.json`-Marker (schema==1, appId==`com.metrolist.desktop`); laedt `metrolist-installer-windows-<arch>-<version>.exe` mit **SHA-256-Verifikation** nach `<root>/manager/MetrolistManager.exe`, startet `update --pid <pid>`. **Externer Updater = MetrolistManager** (eigenes Repo `MetrolistGroup/MetrolistManager`, .NET Single-File). macOS/Linux: nur Download-URL. Nightly: Tag `nightly`, Asset-Digest-Vergleich. Assets: `-windows.zip`, `-macos-<arch>.dmg`, `-linux-<arch>.AppImage`.

## Packaging (Ist-Zustand)

- Release-Assets: Windows portables ZIP + ARM64-ZIP, Windows **Installer EXE** (aus externem MetrolistManager), Linux **AppImage** (+`.zsync`), macOS **DMG** (arm64+x64), Native-Image-Varianten. Deb/Rpm nur Gradle-konfiguriert, nicht released. MSIX nur SignPath-Test.
- Weitere Distribution: **Flatpak** (`com.metrolist.desktop`, GNOME Runtime 51), **AUR** (metrolist-git Source + metrolist-bin), **Nix** (flake.nix), **Homebrew** Cask, **winget**, **Scoop** (extern). Templates aus `packaging/release.json`.
- **Packaging-JDK: Java 25.0.5.1+ PFLICHT** (CVE-2026-114938) — lokales JDK ist 21! jlink-Module jdk.accessibility/jdk.crypto.mscapi/jdk.security.auth.

## CI (23 Workflows)

- ci.yml (schedule+PR, pfadbasiert via `ci_paths.py`), nightly.yml, release.yml (Tags `v*.*.*`), build-desktop.yml, build-desktop-native.yml, build-android/ios.yml, build-ffmpeg-cache.yml, reusable-desktop-{linux,windows,macos,native,verify}.yml, reusable-windows-manager.yml (externes MetrolistManager-Repo), reusable-android/ios-build.yml, reusable-finalize-sentry.yml, verify-aur-package.yml, verify-repository-checks.yml (Flatpak), **rust-ci.yml** (in dieser Rewrite-Session neu angelegt), pr-ai-disclosure.yml, reporter-labels.yml, update-ai-models.yml.
- Makefile-Targets: deps, build, run (`:desktopApp:run`), dist, build-appimage, aur-install, flatpak-*, android-*, ios-*, test, test-desktop, lint/format (ktlint), clean.

## Risiken

1. Nucleus-Framework tief verwurzelt (Tray/MPRIS/SMTC/Wayland-Window/Taskbar) → in Rust neu (tray-icon/ksni, zbus/mpris, SMTC COM, wayland).
2. Custom Window Frames + Wayland-Skalierung + Hyprland-Pinning = viel nativer Code neu zu schreiben.
3. WebView (Login/PO-Token) → wry/tao waere Ersatz, aber "kein WebView"-Constraint kollidiert mit PoToken-/Login-Flow (siehe `youtube.md`).
4. Update-Vertrag mit externem MetrolistManager (Registry+install.json) einhalten oder eigenen Updater bauen.
5. JVM/jlink/jpackage/CDS entfaellt komplett → Packaging auf native Binaries umstellen; Recipe-Templates wiederverwendbar.
6. **Java 25 Pflicht fuer Original-Builds** — lokale Umgebung hat nur JDK 21 (Baseline-Blocker, siehe `../VISUAL_DIFFS.md`).
