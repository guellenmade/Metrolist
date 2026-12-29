# Inventar: Playback, Audio, Video, Downloads, Casting, Equalizer

Read-only-Subagenten-Bericht (inv-playback), Basis-Commit `37b42e293d8c0d0b697ca0c9ff589d97c93f9269`.
Bereich: `shared/src/commonMain/kotlin/com/metrolist/shared/{playback,ui/player,ui/playback,equalizer,cast,ui/sound}/`, `jvmSharedMain`/`desktopMain`-Pendants, `opusDecoder/` (Struktur). ~110 Dateien, ~49.800 Zeilen.

## Player-Engine (zentral!)

- **Desktop: EIGENE FFmpeg-Pipeline via JavaCPP** (`org.bytedeco.ffmpeg` 8.1.2-1.5.14), **KEIN Media3/mpv**. `FFmpegFrameGrabber` (1919 Z.), `AudioPlayer` (eigene decode/render/seek-Threads), `AudioRenderer` (1442 Z.), `MusicPlayer` (**3153 Z.**, Top-Orchestrator: Preload/Gapless/Recovery/Crossfade/Automix/Video/Queue), `VideoPlayer` (1390 Z., hwaccel=auto, NV12/YUV420P/BGRA, BT709/601/2020, Frames als Skia-Bitmaps).
- Audio-Out: `AudioSink`-Interface; `PipeWireAudioSink` (JNA, libpipewire-0.3.so.0 ≥ 1.2.7), `JavaSoundSink` (javax.sound.sampled), `LinuxAudioOutput`-Fallbackkette (PipeWire→ALSA), Windows DirectSound + `WindowsAudioScheduling` (JNA Ring-Buffer-Fix). Geraete-Enumeration + `PipeWireDeviceMonitor`.
- Android: Media3/ExoPlayer + `opusDecoder` (vendorter Media3-Opus-JNI, libopus 1.6.1 Submodule, nur ARM-ABIs) — im Rust-Rewrite obsolet, stattdessen opus/libopus direkt.
- Automix (Beat-matched Transitions): extern `org.metrolist.beatweave` 0.10.0 (BeatThis, ONNX-Runtime excluded), `MixDsp` (Biquad/ThreeBandEq/Reverb/Echo/Delay/PeakLimiter), TimeStretch, KeyDetector; **Desktop-Automix NUR Linux freigeschaltet**.

## Common-Playback-Logik (gut portierbar)

- `PlayerSession`-Interface (StateFlows + Kommandos), `MusicQueue` (Shuffle displayedEntries vs originalEntries, Snapshots, Undo, Checkpoint-Persistenz 30s), QueueSource (added-manually/auto-mix/recommended), SpreadShuffle.
- `SleepTimerController` (Default 15 min, 60s-Fade, finishCurrentSong, stopAfterCurrentSong, stopAtEndOfPlaylist; **Live-Streams bei Ablauf pausiert** = Basis-Commit-Fix).
- Crossfade (Equal-Power cos/sin, max 15s, Same-Album-Gapless, Skip-Fade 300ms); Normalization (LUFS, Gain −15…+3dB, tanh-Limiter); `playbackOutputGain` = Volume×Normalization×SleepTimer×Transition.
- Recovery: PlaybackFailureClassifier, PlaybackRecoveryPolicy (RETRY_SAME_URL/REFRESH_URL/INVALIDATE_NETWORK/REFRESH_TOKEN), Progress-Watchdog, TokenlessStreamRenewal, SabrDownloadRenewal.
- Silence-Skip, SponsorBlock (Kategorien sponsor/selfpromo/interaction), PauseOnMute.
- Opus-Container common: `WebmOpusDemuxer` (EBML/Lacing), `OpusMp4Remuxer` (WebM→MP4 dOps/elst) — Tests vorhanden.
- Reporting: `YouTubePlaybackReporter` (901 Z.), WatchTimeSchedule/Segments, PendingYouTubePlaybackReportStore.

## Streams/Downloads (jvmShared)

- `HttpRangeInputStream` (711 Z., SeekableMediaSource), `SabrInputStream` (651 Z., Cache-Backing), DirectMediaRedirectInterceptor (nur vertrauenswuerdige Medienda-Endpunkte).
- `SabrAudioDownload` (Chunks unveraendert, max 512MiB, 16MiB Headroom, Token-Renewal); PlaybackPreCache (1MiB, 1500ms Delay, 2 Songs voraus); `DirectPlaybackCache` (939 Z., max 8 Captures à 512MiB, `playback-*.part`, reconcileDirectory); AudioContainerCheck (MP4/WebM EBML/ftyp).
- Download-Speicherort: `$XDG_DATA_HOME/metrolist/downloads` (`DownloadManager.getDefaultDownloadDir()`, siehe `desktop.md`).

## Casting (6 Protokolle!)

- `CastProtocol`: FCAST, GOOGLE_CAST, DLNA, SONOS, SENDSPIN, SENDSPIN_SERVER. `CastSession`-Interface (load/play/pause/seekTo/setVolume/stop).
- Discovery: mDNS (JmDnsCastDiscovery 3.6.5, `_fcast`/`_googlecast`/`_sendspin._tcp.local.`) + SSDP fuer DLNA.
- Google Cast: **EIGENE OpenScreen-Implementierung ohne Cast-SDK** (JSON, DeviceAuth Namespace `urn:x-cast:com.google.cast.tp.deviceauth`, CastSocket TLS).
- DLNA: eigene UPnP-Implementierung (`DlnaSession` 1139 Z., SOAP AVTransport/RenderingControl/GroupRenderingControl, Sonos RINCON/Zonen, Samsung-Erkennung, DIDL-Metadaten, **XML-Haertung** disallowDlnaDoctype/XInclude-Reject).
- FCAST: eigenes JSON-Protokoll (MEDIA_ITEM_END=1, v3).
- **Sendspin: KOMPLETTE Eigenentwicklung** — WebSocket `/sendspin` (Ktor), Rollen source/player/metadata/controller@v1, 20ms-Chunks, flac/pcm (44.1/48kHz, 16/24bit), **EIGENER FLAC-Encoder nach RFC 9639**, Noise-Handshake (ChaChaPoly/Curve25519), **CPace-Pairing**, Clock-Sync, Credentials. Desktop-Decoder FFmpeg-basiert.
- `JvmCastManager` (1025 Z., Default-Stream-Port 57643), `CastProxyServer` (700 Z., lokaler HTTP-Proxy mit Range+Token, nur googlevideo-URLs), ProgressiveMp4 (fMP4→progressiv fuer schwache DLNA-Renderer).

## Equalizer

- `ParametricEqualizer`: RBJ-Biquads (PK/LSC/HSC/LPQ/HPQ), Preamp −12…+12dB, Peak-Limiter; max 20 Baender, ±30dB, 20–20000Hz, Q≤20. `EqualizerProfiles`: **11 Presets** (FLAT/COMMUTE/BASS/TREBLE/VOCAL/POP/ROCK/ELECTRONIC/ACOUSTIC/LOUDNESS/V_SHAPE, je 10 Baender), AutoEq/Equalizer-APO-Import, **Persistenz als JSON in Settings** (`equalizerProfilesJson` etc.). `AutoEqCatalog` laedt von raw.githubusercontent.com (Netzwerk!). AudioSpectrumMeter 18-Band FFT.

## UI (Neuentwicklung in Slint)

- `ui/player/`: PlayerScreen (**3815 Z.**), PlayerLayout (2456), QueueScreen (2093), FullscreenPlayer, PlayerArtworkBackground (905), PlayerBottomControls, PlayerProgressSlider u.v.a. `ui/playback/`: PlaybackController-Interface/PlaybackUiState.

## Tests & Fixtures

- SendspinCryptoTest (RFC 7748/8439, CPace-Vektoren), WebmOpusTest (reales Fixture), CastProtocolTest (~20 Tests: DLNA/GCast/FCAST/Proxy/Ranges/SSDP), DlnaXmlContract + Regression-Tests (XInclude-Reject), SendspinFlacTest (Roundtrip via FFmpeg), AudioDecoderTest.
- Fixtures: `shared/src/desktopTest/resources/ffmpeg/` (opus-251.webm, aac-140.m4a, hls-*.ts, hls.m3u8, canvas-source.mp4); opusWebmFixture zur Build-Zeit generiert.
- **KEINE Tests** fuer MusicQueue/SleepTimer/Crossfade/ParametricEqualizer/MusicPlayer. Live-SABR-Test opt-in (`runLiveDesktopSabrPlaybackTest`).

## Risiken

1. FFmpeg-Pipeline (4500+ Z.) → Rust ffmpeg-next/Symphonia + eigener Renderer; Gapless-Handoff/Seek-Versioning/Automix-Splicing tief verzahnt.
2. Audio-Out: pipewire-crate/cpal/rodio; Windows-Scheduling-Workarounds neu denken.
3. Sendspin komplett portieren (snow/curve25519-dalek/chacha20poly1305/tokio-tungstenite + FLAC-Encoder); durch Krypto-/FLAC-Tests gut spezifiziert.
4. Google Cast (OpenScreen+DeviceAuth) und DLNA selbst gebaut → aufwendig; CastProtocolTest/DlnaXmlContract als Spezifikation.
5. SABR+Stream-Resolution in innertubex (siehe `youtube.md`).
6. Automix haengt an beatweave (ONNX) — klaeren.
7. MPRIS/MediaSession/Audio-Fokus liegen in `desktopApp` (siehe `desktop.md`).
8. Player-UI komplett neu (PlayerScreen 3815 Z.).
