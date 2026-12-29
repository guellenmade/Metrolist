# Inventar: YouTube/InnerTube, API, Network, Auth, Lyrics, Recognition

Read-only-Subagenten-Bericht (inv-youtube), Basis-Commit `37b42e293d8c0d0b697ca0c9ff589d97c93f9269`.
Bereich: `shared/src/commonMain/kotlin/com/metrolist/shared/{api,youtube,network,auth,recognition,constants}/` sowie `jvmSharedMain`/`desktopMain`-Pendants. Ca. 34.000 Zeilen Kotlin in commonMain allein.

## Zentral

- `YouTubeRepository.kt` (**3362 Z.**) = Fassade mit ~60 Methoden: Account, Home/Browse, Library, Artist/Album, Playlists (inkl. Collaboration/Invites), Podcasts, Suche, Player-Infos (player/next/getQueue), Likes/Votes, Uploads (max 314.572.800 Bytes, mp3/m4a/wma/flac/ogg/opus), History, Playback-Tracking, Radio, Music-Video-Counterpart (Cache TTL 30d). Response-Limits 2/4/16 MiB. Operations-Auslagerungen: YouTubeSearchOperations (755), YouTubeBrowseOperations (412), YouTubePlaylistEdits (651) u.a.
- **InnerTubeX = EXTERNE Library** `com.github.MetrolistGroup.innertubex`, **Commit-Pin `9470423464f7ed4de400810feb8bb3a42f2b7303`** (`gradle.properties` `innerTubeXVersion`). GESAMTE InnerTube-/Streaming-Logik (Endpunkte, Client-Konstanten, Visitor-Data, SAPISIDHASH-Signierung, Cipher/NSIG, SABR, PoToken) steckt DORT, nicht im Repo. Nutzungs-Vertrag: `sessionSnapshot()` (85×), `hasSapCookieAuth()` (41×), `browse()` (19×), player/next/getQueue/feedback/search/accountMenu, likeVideo/createPlaylist/addToPlaylist/uploadSong/registerPlayback/fetchFreshVisitorData/fetchCaptionText/transcriptCues; Clients **WEB_REMIX (67×)**, ANDROID, WEB, IOS, ANDROID_MUSIC; `extraction.{StreamExtractor, InnerTubeExtractor, …}`, `cipher.{YouTubeCipherService, RemotePlayerConfigStore}`, `sabr.{SabrAudioStream…}`, `potoken.{PageBoundPoTokenMinter…}`.
- Player-Cipher-Konfig aus **Remote-Registry `MetrolistGroup/faraday`** (`Settings.DEFAULT_FARADAY_PLAYER_CONFIG_URL`, ETag-Cache) — ohne diese keine Streaming-URLs.
- DI via Koin 4.3.0-Beta1 (`youtube/di/SharedModule.kt`): StreamExtractor=InnerTubeExtractor, StreamResolver=DefaultStreamResolver, ClientFallbackStrategy=ContentAwareFallbackStrategy, TokenProvider=PlatformTokenProvider.
- Parser: ~10 eigene Parser (~4.000 Z.) auf YouTube-Renderer-JSON + toleranter Eigenbau-JSON-Decoder (Depth-Limit 128, Telemetry-Filter).

## Auth

- **Cookie-basiert, KEIN OAuth**: SAPISID/`__Secure-3PAPISID`/`__Secure-1PAPISID` + visitorData + dataSyncId (Format `<page>||<user>` Brand-Accounts) + authUser. `AuthManager` (627 Z.): saveCredentials/validateAndSaveCredentials (isolierte Candidate-Session)/restoreSession (frische visitorData)/clearAllCredentials. Session-State-Maschine: SessionSnapshot-Generationen, 401→Expired-Notice, delegatedSessionResolution. Speicherung in `Settings.shared` (SecureSettingsKeys). Login-UI/Cookie-Flow liegt in `ui/` (nicht untersucht).

## Playback/Streaming

- `StreamResolver`-Interface → `PlaybackResource` (url, headers, itag, mimeType, codecs, bitrate, loudnessDb, expiresAt, videoUrl, sabrBootstrap, playbackTracking, Range-Chunks, Live-Flag). `DefaultStreamResolver` (1533 Z.): Cache, HLS-Parsing, Client-Fallback via PlaybackClientCatalog, CUTOFF_PROFILES.
- **PoToken: Desktop minted Page-bound PO-Tokens in VERBORGENER WebView** (WebView2/WKWebView/WebKitGTK, `PageBoundPoTokenMinter`, BotGuard) mit engine-korrektlem UA; Cache max 32, Idle-Unload 15s; Fallback tokenlose Clients `VISIONOS_0_1`/`IOS_PRODUCER` (progressive 360p) bei Rejection (TTL 30 min). → **Groesstes Risiko fuer Rust+Slint** (WebView-Verbot kollidiert).
- SABR-Streaming proprietär in innertubex; Alternativen direkte/HLS-URLs. Cooldowns: 429→Retry-After-Pause, ≥2 Failures→Trip.

## Network

- Ktor **3.6.3** + OkHttp **5.5.1**; BoundedResponse (harte Limits); OfflineModeGuard (Ktor-Plugin, canceliert Requests, lokale Hosts ausgenommen); PublicArtworkDns (**SSRF-Schutz**: googleusercontent/ggpht/ytimg nur oeffentliche IPs); Artwork max 12 MiB HTTPS:443; Timeouts 30/15/30s; expectSuccess=false; Windows: WindowsTrustStore (ROOT-KeyStore), WindowsProxyAuthenticator (NTLM/Negotiate via JNA SSPI), SystemProxySelector (SOCKS-Fix).

## Lyrics (`api/lyrics/`)

- `LyricsClient` dispatch auf **12 Provider**: LYPRIO (eigener Metrolist-Service, **HMAC-SHA256 `X-Lyprio-Signature`**, Key aus BuildConfig/Gradle-Property — **SECRET, nicht committen**), BETTERLYRICS (TTML, 1098 Z., inkl. Unison), LRCRED, UNISON, LIMUSIC, SIMPMUSIC, LRCLIB (lrclib.net), KUGOU, PAXSENIX (716 Z.), YOUTUBESUBTITLE (Caption-Tracks, ASR-Erkennung), YOUTUBE (Music-Lyrics via next/browse), AUTO/USER.
- Internes Format **MLX**: MlxBuilder (357)/MlxParser (714)/MlxJsonParser (253) — Sektionen [meta]/[song]/[agents]/[lyrics]/[romanlyrics]/[translatedlyrics]…, Wort-Timestamps; Limits 8MiB/5000 Zeilen/16KiB/Zeile/20000 Wort-Marker. LRC (`LrcTiming` Offset), TTML (eigener XmlParser 300 Z., Limits 512KiB/Depth 64).
- LyricsEditor (683 Z.), MusicVideoLyricsRetimer (690 Z.), **LyricsTranslationClient (1677 Z., ~15 KI-Provider**: OpenRouter/OpenAI/Anthropic/Gemini/DeepL/Mistral/Groq/DeepSeek/x.ai/Perplexity…), Romanizer via glyphmind 0.3.0 (JitPack) + Google translate.

## Recognition

- **Shazam**: POST `amp.shazam.com/discovery/v5/...` mit `signature{samplems,timestamp,uri}`, zufaellige Geolocation/Timezone, rotierende Dalvik-UAs; Rate-Limit 1200ms, 3 Versuche, Cache 5min/32. `ShazamSignatureGenerator` (284 Z.) = **EIGENER FFT-Signatur-Generator** (16kHz, FFT 2048, Hanning, Peak-Spreading 4 Baender, max 255 Peaks/12s, Base64) — gut portierbar, Test vorhanden. Recording 12s, resample16BitMono.

## Scrobble-APIs (in `api/`)

- `LastFM.kt` (869 Z., signierte POSTs, getMobileSession/updateNowPlaying/scrobble/love/getListeningHistory/getArtistInfo), `ListenBrainz.kt` (validateToken/updateNowPlaying/scrobble), `TealFm.kt` (337 Z., AT-Proto/XRPC), `ReturnYouTubeDislike.kt`.

## Artwork/MusicVideo

- `AnimatedArtworkService` (1830 Z.): animierte Cover via itunes.apple.com/search|lookup + music.apple.com HLS; `MusicVideoResolver`/`Matcher` (Audio↔offizielles Video/Live).

## Tests & Fixtures

- commonTest `api/`: YouTubeItemParserTest, YouTubeAccountParserTest, YouTubeJsonDecoderTest, YouTubeMetadataParsingTest, HomePageParsingTest, EpisodeBrowseParsingTest, NewPodcastEpisodeParserTest, UploadValidationTest, AnimatedArtworkMediaPlaylistTest; lyrics: MlxParserTest, XmlParserTest, LrcConversionTest, EnhancedLrcPrefixTest, LrcLib/LrcredProviderTest, GoogleRomanizationFailureTest; recognition/ShazamSignatureGeneratorTest.
- jvmSharedTest: ArtistAudienceFixturesTest + `resources/youtube/artist-counts/*.json` (25 Locales); desktopTest: GreyedAlbumTest, PlaylistHeaderTest, UnavailablePlaylistTest, PlaylistCopyImportTest, MlxLyricsTest + `resources/youtube/*.json`-Fixtures.
- **Live-Tests opt-in** (`INNERTUBE_TOKEN_BASE64`/`innertube_cookie.txt`, Flags `runLiveInnerTubeClientTests`): LiveInnerTubeSuite.kt, LiveIosSabrAudioTest.kt — niemals als live verifiziert darstellen ohne Tokens.

## Risiken

1. **InnerTubeX komplett nachbauen** (oder Rust-Alternative evaluieren) — Herzstueck, Commit-gepinnt, keine stabile Version.
2. **PoToken/BotGuard-WebView** → mit "kein WebView"-Constraint nicht 1:1 umsetzbar; tokenlose Fallbacks = Qualitaetsverlust. Klaerungsbedarf (Stop-Risiko).
3. Faraday-Remote-Cipher-Konfig-Vertrag uebernehmen.
4. ~4000 Z. Parser auf fragiliem Renderer-JSON; Fixture-Tests 1:1 als Rust-Vorlage nutzbar.
5. Lyrics: 12 Provider + Mlx + Editor + Retimer + KI-Uebersetzung — Scope-Entscheidung noetig.
6. Lyprio-HMAC-Key ist Secret (BuildConfig).
7. Cookie-Auth-Session-Maschine exakt replizieren.
