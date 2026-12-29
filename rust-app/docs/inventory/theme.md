# Inventar: Theme, Design, Icons, Ressourcen/Lokalisierung

Read-only-Subagenten-Bericht (inv-theme), Basis-Commit `37b42e293d8c0d0b697ca0c9ff589d97c93f9269`.
Bereich: `shared/src/commonMain/kotlin/com/metrolist/shared/ui/theme/`, `ui/design/`, `ui/icons/`, `shared/src/commonMain/composeResources/`.

## Kernfakten

- Material 3 Expressive aktiv: `MaterialExpressiveTheme`, `MotionScheme.expressive()`, `ExperimentalMaterial3ExpressiveApi`. Versionen (`gradle/libs.versions.toml`): JetBrains material3 **1.13.0**, androidx material3 **1.6.0-alpha03**, compose-multiplatform **1.13.0**, androidx compose **1.14.0-alpha03**, **material-kolor 6.1.0**, coil3 **3.7.0**, kotlin **2.5.0**, material3-adaptive 1.4.0-alpha01.
- ZWEI `MetrolistTheme`-Overloads: `Theme.kt` (statisch, hartkodierte LightColors/DarkColors, primary `0xFF1B5E20`/`0xFF81C784`, ignoriert `MetrolistTypography`/`Shapes`) vs. `CommonTheme.kt` (dynamisch, 339 Z.). Aufrufstellen nicht untersucht.
- Dynamic Color in `CommonTheme.kt` via material-kolor `dynamicColorScheme(specVersion = SPEC_2025)`; `DefaultThemeColor = 0xFF6750A4`, `ArtworkFallbackSeedColor = 0xFF4285F4`; 9 `ThemePaletteStyle` (TONAL_SPOT/VIBRANT/EXPRESSIVE/RAINBOW/FRUIT_SALAD/MONOCHROME/NEUTRAL/CONTENT/DYNAMIC); `resolvePaletteStyle()` ist die Spezifikation.
- Artwork-Seed: `rememberArtworkSeedColor` (Coil3) → `expect ThemeColorExtractor` → `selectArtworkSeedColor` (128x128-Sampling, Alpha<128 skip, `Score.score`) → `dynamicArtworkPaletteStyle` (Chroma<24 Neutral, <48 TonalSpot, sonst Vibrant; Fallback→Monochrome).
- Pure Black = Transformation `ColorScheme.pureBlack()` (surface/background/surfaceDim/surfaceBright/surfaceContainer*/surfaceVariant → Black), angewendet bei `darkTheme && pureBlack`. Player-Sonderfall: `LocalPlayerDarkThemeColorScheme`.
- Legibility: `isLegible()` 12 Rollen, `MIN_TEXT_CONTRAST = 4.0`, `MIN_CONTROL_CONTRAST = 2.5`, `orIfIllegible`-Fallback auf Default-Seed.
- Typografie (`Typography.kt`, `MetrolistTypography`): 15 Styles, M3-Standard: displayLarge 57/64/-0.25 Bold, displayMedium 45/52, displaySmall 36/44, headlineLarge 32/40, headlineMedium 28/36, headlineSmall 24/32 (Bold), titleLarge 22/28, titleMedium 16/24/0.15, titleSmall 14/20/0.1 SemiBold, bodyLarge 16/24/0.5, bodyMedium 14/20/0.25, bodySmall 12/16/0.4, labelLarge 14/20/0.1, labelMedium 12/16/0.5, labelSmall 11/16/0.5 Medium. Locale-abhaengig (`currentAppLocaleList`, `localeAwareSystemFontFamily` expect).
- Shapes (`Shapes.kt`): `MetrolistShapes` extraSmall 16, small 20, medium 24, large 28, extraLarge 32dp + `largeIncreased`/`extraLargeIncreased`/`extraExtraLarge`, alle `.morphSafe()`. `ComponentShapes`: Card 20, BottomSheet top 32, SmallThumbnail 8, Thumbnail 12, AlbumArt 32, MenuExterior 28, MenuGroup 20, MenuItem 8, SearchExterior 24, SearchItem 6; `gridCellShape()` 12dp, `gridCellInset()` 4dp.
- `MdSpacing`: xxs 4, xs 8, sm 16, md 24, lg 32, xl 48 dp.
- `AppearanceDensity.kt`: Landscape-Staffeln ≥840→1.15, ≥720→1.1, ≥600→1.05; Small-Screen (width/360) coerceIn 0.85..1; User-Scale; ueberschreibt fontScale/`TextUnit.toDp()`/`Dp.toSp()`.
- `ColorSchemeMotion.kt`: `animateColorScheme` interpoliert alle 44 Rollen in 8 diskreten Steps, respektiert `MotionDurationScale` + `rememberReducedMotion` (expect).
- `MorphSafeRoundedCornerShape`: Workaround fuer Compose-Bug (negative Ecken durch Spring-Overflow) — in Slint entfaellt, Radien bleiben Vertrag.
- `ExpressiveMiniPlayerShape` (`design/expressive/theme/`): Squircle mit kubischen Beziers, `smoothnessPercent = 60`, ~155 Z. `ExpressiveMiniPlayer.kt` (474 Z.): Hoehe 64dp, RingedArtwork 38dp, ProgressRing 54dp, `WavyCircularProgressIndicator`, Swipe, Marquee, rotierendes Artwork, Settings `expressiveMiniPlayerButtons`/`CookieArtwork`/`ShapeMotion`.
- Icons: `materialSymbol()` 960x960 Viewport, `translationY = 960f` Y-Flip, `autoMirror` (RTL). `MetrolistIconsFilled` 73, `Outlined` 85, `Rounded` 16, `Brand` 7 (Discord, LastFm, Token, Github, Telegram, Instagram, BuyMeACoffee), `AutoMirrored` 24, `SongStatusIcons` 4 (10dp, feste Farben Explicit/Saved `0xFFBFC8CC`, Liked `0xFFF2B8B5`, Downloaded). Generator: `scripts/generate_material_symbols.py`.
- Strings: `values/strings.xml` **3166 Keys** (eindeutig), 283 `translatable="false"`, 658 mit `%1$d`-Formatargs, **50 Plurals**/100 Items. **61 Locale-Verzeichnisse**; stark unterschiedlich (de 2733, cs 2724, ru 2844, pl 2857, fr 2837, ko 2837 vs. az 94, ckb 0, jv 0). `values-lol` Pseudo-Locale, `values-en` nur 323-Key-Overlay (Attribution-Kommentar, Source-Revision 6ee482c). Legacy-Codes: `in`, `iw`, `nb-rNO`, `b+hi+Latn`, `fil`, `ckb`.
- `composeResources` sonst: `drawable/` (library_cover_*.webp, metro_train.webp, logo.png, logo_foreground.xml Android-Vector), `files/mix/beats.mbm` (1,4MB Binaer, Format unklar), `files/licenses/{beatweave,glyphmind,google-sans-flex,openscreen,opus}/` (MIT, Apache-2.0, CC-BY-2.0-FR, CC-BY-SA-4.0, OFL u.a.). Kein `font/`-Verzeichnis. Gesamt 9,7MB.
- Tests: KEINE fuer Theme/Icons/Design. Einziger Bezug: `LegacySettingsMigrationTest.kt` nutzt Keys `"pureBlack"`/`"pureBlackMiniPlayer"`.

## Risiken fuer Rust+Slint

1. **Groesster Block: material-color-utilities-Port** (HCT/CAM16, Score, 9 Paletten-Stile, SPEC_2025) — fuer Dynamic Color Pflicht.
2. Slint hat kein `MaterialExpressiveTheme`/`MotionScheme`/`LoadingIndicator`/Shape-Morphing — Expressive-Look manuell nachbauen.
3. Pure Black als Post-Processing auf Dark-Scheme abbilden.
4. `appearanceDensity` ist Compose-spezifisch — als Skalierungs-Layer nachbauen, sonst divergierende Textgroessen.
5. Icons: 209 Pfade konvertieren (Y-Flip, autoMirror/RTL), Generator-Skript nutzen.
6. Lokalisierung: 3166 Keys/50 Plurals/61 Locales, CLDR-Plural-Engine noetig, positionsbasierte Formatargs, Legacy-Codes auf BCP-47 mappen, `translatable="false"` respektieren.
7. Charakterisierungstests (Golden Values) fuer `themeColorScheme`/`selectArtworkSeedColor`/`parseThemeSeedColor`/`resolveAppLocaleList`/`appearanceDensity`/`contrastRatio` ableiten — im Original nicht vorhanden.
8. `beats.mbm`-Format klaeren; Lizenztexte `files/licenses/` weiter mitfuehren; GPLv3-Attribution erhalten.

## Offen (nicht belegbar aus dem Bereich)

- Welche `MetrolistTheme`-Overload produktiv aufgerufen wird; Actuals der 4 expect-Deklarationen; Font-Einbindung (google-sans-flex OFL deutet auf Google Sans Flex); `beats.mbm`-Format; Generator-Skript-Details.
