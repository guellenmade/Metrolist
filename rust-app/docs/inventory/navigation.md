# Inventar: Navigation & Screens

Read-only-Subagenten-Bericht (inv-nav), Basis-Commit `37b42e293d8c0d0b697ca0c9ff589d97c93f9269`.
Bereich: `shared/src/commonMain/kotlin/com/metrolist/shared/ui/navigation/`, `shared/src/commonMain/kotlin/com/metrolist/shared/ui/screens/` (Listing), navigationsbezogene Dateien in `desktopApp/src/jvmMain/kotlin/com/metrolist/desktop/ui/`.

## Routen (Screen.kt, androidx.navigation3, `@Serializable sealed class Screen : NavKey`) — 44 Eintraege

- 31 data objects: Home, Library, Search, EasterEgg, Settings, Statistics, Wrapped, Recognition, RecognitionHistory, Login, TokenLogin, SwitchChannel, Integrations, Discord, LastFm, ListenBrainz, ListenTogether, ListenTogetherSettings, ListenTogetherServer, ListenTogetherBlockedUsers, ListenTogetherLogs, History, AndroidAuto, Storage, Downloads, BackupRestore, PlaylistImport, Updates, UpdateDetails, About, Devtools, PlaybackBenchmark
- 13 data classes: `SettingsPage(page: SettingsPageId, launchId)`, `StatisticsDetail(detail, period, dateRange?, mode)`, `Album(id, gallery, artworkSource?)`, `Artist(id)`, `AboutArtist(id, name, artist?)`, `Playlist(id, galleryEnabled, thumbnailHint?)`, `Podcast(id)`, `HomeSection(key, title, section?)`, `Browse(browseId, params?, title?, startVideo, artistId?)`, `AutoPlaylist(type)`, `AlbumSeed(id, title, thumbnail?)`
- Helper: `navigationId` (nur Home/Library/History/Statistics/ListenTogether), `screenForNavigationId(id)`, `visibleSidebarScreens(config-String "id:visible,...")`
- Beobachtung im Original: `Screen.Downloads` und `Screen.PlaylistImport` fehlen in der `serializersModule`-Registrierung (laufen ueber `polymorphicDefaultSerializer`).

## Desktop-Navigation (AppLayouts.kt, `DesktopNavigationScaffold`)

- 5 Tabs, Icons (Outlined = unselected / Default|Filled = selected):
  - HOME: `Outlined.Home` / `Default.Home`, String `home`
  - LIBRARY: `Outlined.LibraryMusic` / `Default.LibraryMusic`, String `filter_library`
  - HISTORY: `Outlined.MusicHistory` / `Filled.MusicHistory`, String `menu_history`
  - STATISTICS: `Outlined.SsidChart` / `Filled.SsidChart`, String `statistics`
  - LISTEN_TOGETHER: `Outlined.Group` / `Filled.Groups`, String `desktop_navigation_together`; Fallback `QuestionMark`
- Reihenfolge aus persistierter `LibraryState.sidebarNavItems` (umsortierbar); Sichtbarkeit pro `NavItem.visible`; LISTEN_TOGETHER komplett ausgeblendet bei `!Settings.listenTogetherEnabled`; unbekannte IDs verworfen.
- Editor (`SidebarEditor` in `AdaptiveNavigationScaffold.kt`): Drag-Reorder (`sh.calvin.reorderable`) + Sichtbarkeits-Checkboxen, nur im Rail-Modus, persistiert via `saveSidebarNavItems`/`reorderSidebarNavItems`.
- Top-Level-Routen Desktop (Main.kt): Home, Search, Library, History, Statistics, ListenTogether; `startRoute` aus `desktopDefaultOpenTab` ("SEARCH"→Search, "LIBRARY"→Library, sonst Home).
- Route→Screen-Mapping Desktop in `AppContentHost.kt`: Artist→ArtistScreenHost, AboutArtist→AboutArtistScreenHost, Playlist→PlaylistScreen, Album→AlbumScreen, HomeSection/Browse→BrowseScreen, Podcast→PodcastScreen, Search→SearchResultsList, AutoPlaylist→LocalPlaylistScreen (top100/downloaded/cached/uploaded/liked), Library→LibraryScreen, Statistics→StatsScreen, ListenTogether→ListenTogetherScreen, History→HistoryScreen, ListenTogetherBlockedUsers→eigener Screen, `else`→HomeScreen (verschluckt unbehandelte Routen).

## Desktop-Besonderheit: Overlays statt Routen

- Player: keine Route — `StandardBottomPlayer` (unten), `TopBarWithPlayer` (FocusedLayout), `FullscreenPlayerView` via `PlayerState.isExpanded`.
- Miniplayer: eigenes Fenster `MiniplayerWindow()` via `PlayerState.showMiniplayer` (Hyprland-Pinning).
- Queue: `UiState.showPersistentPlayerDrawer` + `DesktopQueueContent`/`PersistentPlayerDrawer` (docked/Overlay je nach Breite, `PaneResizeHandle`, Pref `desktopQueuePaneWidth`).
- Lyrics: `UiState.showLyricsDrawer` + `DesktopLyricsContent`/`LyricsDrawer` (`desktopLyricsPaneWidth`).
- Settings: Desktop nutzt `UiState.showSettings` + `SettingsOverlay` + `selectedSettingsPage` (NICHT `Screen.Settings`); Login/TokenLogin/SwitchChannel/Discord als Dialoge.
- Search: Route `Screen.Search` + `FloatingSearchOverlay` via `UiState.showFloatingSearch`.
- TitleBar: Back/Forward/Refresh (`TopBarNavigationButtons`, `LayoutUtils.refreshAction(route)`), `M3ExpressiveSearchBar`, Menueleiste `DesktopMenuBar` (`navigateToMainTab`).

## Navigation-State

- `rememberNavigationState`: ein `NavBackStack` pro Top-Level-Route + `forwardRoutes`-Stack; `Navigator.navigate/goBack/goForward/navigateToRoot`; Routen serialisiert persistiert (Saved-State) → Migrationsvertrag; `SettingsPage.launchId` ersetzt oberstes Stack-Element.
- `navigationPattern`: Expressive-Transition bei Album (ausser Quelle Library/Downloads/AutoPlaylist/Playlist mit LP-Praefix) und Artist→AboutArtist; `NavigationMotion` Scale 0.96/0.8; Predictive Back via `SeekableTransitionState`; Shared-Element `AlbumArtworkTransition`.
- Adaptives Layout: Width-Breakpoints COMPACT/MEDIUM/EXPANDED/LARGE/EXTRA_LARGE, FormFactor TOUCH/DESKTOP/TV/AUTOMOTIVE; Varianten WideNavigationRail / FloatingNavigationBar (Pill 64dp) / SlimNavigationBar (56dp) / ShortNavigationBar; Desktop: `LocalUseDesktopUi`, `DesktopContentMaxWidth` 1200dp, `ContentMaxWidth` 1400dp (`AdaptivePanes`).

## Tests

- KEINE Navigation-/Screen-Tests (`commonTest`, `jvmTest`: 0 Treffer). Nur `@Preview`s (Phone 412x915, Tablet 840x1180, Desktop 1440x900, TV 960x540, Automotive 800x480).

## Risiken fuer Rust+Slint

1. nav3-Modell (Backstack pro Tab, Forward-Stack, Saved-State-Persistenz) nachbauen; Routen-Serialisierungsformat migrieren.
2. Predictive Back / Shared-Element-Morphs haben keine Slint-Entsprechung.
3. Zwei Paradigmen (Screen-Routen vs. UiState-Overlays) verbindlich aufloesen.
4. Sidebar-Konfigformat `"id:visible,..."` + `NavigationId`-Konstanten (in `shared.settings`) verifizieren.
5. Desktop-Besonderheiten: Back/Forward/Refresh, Menueleiste, Shortcuts-Overlay, dockbare Queue/Lyrics-Panes, Miniplayer-eigenes-Fenster.
6. `else`→HomeScreen verschluckt unbehandelte Routen — im Rewrite explizit machen.

## Offen

- `NavigationId`/`NavItem`-Defaults (`shared.settings`) → siehe `data.md`; `LibraryState.sidebarNavItems`-Defaults (`desktop.state.content`); `MobileRoutes.kt` nicht analysiert (mobil, ausserhalb Linux/Windows-Scope).
