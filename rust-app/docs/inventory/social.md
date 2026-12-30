# Inventar: Listen Together, Scrobbling, Discord, Device Connect, Updates, Remote API

Read-only-Subagenten-Bericht (inv-social), Basis-Commit `37b42e293d8c0d0b697ca0c9ff589d97c93f9269`.
Bereich: `shared/src/commonMain/kotlin/com/metrolist/shared/{listentogether,scrobble,discord,deviceconnect,musiclink,update,remoteapi}/`, `jvmSharedMain`/`desktopMain`-Pendants, `listenTogetherProto/` + `metroproto/` (Struktur).

## Listen Together

- WebSocket-Client (Ktor, Binary Frames) zu `wss://metroserverx.meowery.eu/ws` (Default; Custom-Server via Settings). `ListenTogetherManager.kt` **2896 Z.**
- Capability-Negotiation: `supports_protobuf` PFLICHT, `supports_compression` → Gzip. Rollen HOST/GUEST; Room-Code 8 alphanumerisch; Join-Approval, Kick, Host-Transfer.
- Playback-Sync: Actions play/pause/seek/skip/change_track/queue_*/set_volume; Revisionen (revision/host_sequence/track_revision), Queue-Reconciliation (Server-Limits 1000 Tracks/200KiB); Uhr-Sync NTP-aehnlich (Ping 2s initial/15s steady, Pong-Timeout 45s), Drift-Korrektur (Soft ±1,5% Speed bis 60s; Seek bei >750ms), CRC-32 `roomStateHash`; Buffer-Barrieren (BUFFER_READY/WAIT/COMPLETE, Timeouts 30s/25s); Song-Suggestions mit Approval; Reconnect Backoff 1s→60s+Jitter max 15 Versuche; **Session-Persistenz** `Settings.listenTogetherDesktopSession` (6 Felder, Separator `"\n---\n"`); Server-URL-Policy nur `wss://` (ws nur localhost/LAN); Invite-Links `https://metrolist.cc/listen?code=…` + `metrolist://listen-together/<code>`; Moderation-Blockliste; Artwork-URL-Whitelist (ytimg/ggpht/googleusercontent/mzstatic/scdn/spotifycdn, nur https:443).
- Codec: `PortableMessageCodec` (handgeschriebener Protobuf-Wire-Codec; Envelope Feld 1=type string, 2=payload bytes, 3=compressed bool, 4=requestId int64; Limits 256KiB Envelope/2MiB Payload, Gzip ab 100 Bytes, max 16384 Felder) vs. JVM `MessageCodec` (generiertes Protobuf aus `metroproto`-Submodule). **Nachtrag 2026-12-30:** Das Submodule wurde zwischenzeitlich initialisiert (`git submodule update --init metroproto`, Commit c65557e) — `metroproto/listentogether.proto` ist im Working Tree verfügbar und kann als Quelle für den Rust-Codec (prost) dienen; der ursprüngliche Bericht basierte auf dem leeren Checkout.
- Tests: PortableMessageCodecTest (Wire-Hex-Vektoren, Proto3-Defaults, signed int64, Kompression/Limits, Feld-Flood), MessageCodecTest (JVM↔Portable-Kompatibilitaet), ListenTogetherManagerLifecycleTest.

## Scrobbling

- **4 Provider**: LAST_FM, LISTEN_BRAINZ, SONOSPHERE (=ListenBrainz-Client mit eigenem API-Root), TEAL (AT-Proto). `ScrobbleManager` 858 Z.: Schwelle `min(duration × lastFmDelayPercent, lastFmMaxDelay)` ab `lastFmMinDuration`; Live-Songs ausgenommen; Now-Playing pro Provider; Fade-out-Sessions; Device-Connect-Handoff (`DcScrobbleSession`).
- Offline-Pending: Room-Entity `pending_scrobble` + Legacy-JSON-Migration (Korrupte→Quarantaene `corruptPendingScrobblesJson`, max 1MB). Retry: Backoff 30s→6h + Jitter aus id-Hash, `retryAfterMs`; Disposition AUTHENTICATION/PERMANENT→loeschen; **Last.fm Fehler 9→Session expired** (Flag `lastFmSessionExpired`).
- API-Clients in `shared/.../api/` (LastFM.kt 869 Z. signierte POSTs, ListenBrainz, TealFm) — siehe `youtube.md`.
- **KEINE Tests** fuer ScrobbleManager/Sessions/PendingScrobbleStore.

## Discord

- **KEIN klassisches RPC/IPC**: Discord **Gateway WebSocket** (`wss://gateway.discord.gg/?v=10&encoding=json`) mit **User-OAuth2-Token**. OAuth2 **PKCE S256**: authorize `discord.com/oauth2/authorize`, token `/api/v10/oauth2/token`, Redirect `metrolist-auth://discord/callback`, Scopes `openid sdk.social_layer_presence`, **App-ID `1447278780795064401`**; Pending-Auth-Session 120s in Settings.
- Gateway: OP 2 Identify, OP 6 Resume, OP 1 Heartbeat (41250ms), OP 10/11 Hello/ACK, OP 9 Invalid Session, OP 7 Reconnect; Close-Code-Strategie (4000/4004/4001/4002/4010-4014) mit Backoff 1s×2^attempt max 8.
- Presence: OP 3 mit Activity **Typ 2 (Listening)**, `afk:true`, Buttons via `metadata.button_urls`, Limits (128B Texte, 32B Button-Labels, max 2 Buttons), **Sende-Intervall 5s**; Templates `{song.name}`/`{artist.name}`/`{album.name}`/`{song.url}`/`{playlist.name}`; Timestamps positions-/speed-basiert; Artwork via `POST /applications/{appId}/external-assets` (Cache max 128).
- `DiscordRpcManager`: Status Disconnected/Authorizing/Connected, Token-Rotation/Refresh, `fetchCurrentUser` `/users/@me`.
- **KEINE Tests** fuer DiscordRpcManager/Gateway/Auth/Presence (ausser DiscordPendingAuthSecretRegressionTest).

## Device Connect (eigenes LAN-Protokoll)

- WebSocket **TEXT-Frames** JSON-Envelope `DcWire(type,payload,version,encrypted,seq)`; hello_commit+hello klartext, Rest `base64(IV(12)||AES-GCM(ciphertext))` mit **AAD `"metrolist-device-connect-v2:<type>:<seq>"`**; Seq Anti-Replay streng monoton.
- Handshake: **ECDH secp256r1** ephemeral, Hello-Commitment (SHA-256) gegen MITM, Transcript-Hash, Traffic-Keys via **HKDF-SHA256 (EIGENE Variante**: `PRK=HMAC(salt,IKM)`, `OKM=HMAC(PRK,info||0x01)` — **NICHT exakt RFC 5869!), Pair-Secret via HKDF.
- Pairing: Rollen INITIATOR/RESPONDER, Pfade RECONNECT/NEW_PAIR, HMAC-SHA256-Proofs (Phasen identity/reconnect/pair-request/pair-approve/pair-commit), **SAS 6-stelliger Code** (Modulus 10^6), Timeout 5 min, Protokollversion 2. Pair-Store in Settings `deviceConnectPairedDevices` (JSON v1).
- Account-Identitaet: Fingerprint SHA-256(`"metrolist-device-connect-v2/account-scope/<dataSyncId>"`).
- Discovery: mDNS `_metrolist-connect._tcp.` (JmDNS Desktop), TXT deviceId/deviceName/deviceType. Lokaler Server: Ktor CIO Route `/connect`, Bind `::`, nur LAN/Loopback/Link-Local/ULA-Clients. Client: Ktor CIO WS maxFrame 64KiB, Connect-Timeout 10s.
- `DeviceConnectManager` **2856 Z.**: max 8 Connections, Incoming-Admission (2 pending/Host, 4 gesamt), Heartbeat Ping 5s/Timeout 20s, Handshake-Timeout 10s, Auto-Connect-Backoff 30s→10min.
- Playback-Sync (`DeviceConnectRemote` 1571 Z.): Controller/Target, Nachrichten ATTACH/TRANSFER/PULL/STATE/UPDATE/COMMAND/RELEASE/ERROR; Snapshot mit revision/queueRevision/trackRevision/anchorTimeMs; ~20 `DcPlaybackAction`-Kommandos; Chunkung 24KiB/max 8MiB/10s Assembly; Outbox-Dedup (max 16 pending, 5s→Disconnect); Clock-Korrektur alle 10s, Re-Anchor-Toleranz 300ms; Playback-Version 5; Scrobble-Handoff.
- Tests: DeviceConnectCryptoTest, DeviceConnectPitchCodecTest, DeviceConnectManagerIntegrationTest, LocalDeviceServerTest, DeviceDiscoveryIpv6InteropTest. **KEINE Tests** fuer DeviceConnectRemote/Pairing-Ablaeufe.

## Musiclink

- `parseExternalMusicLink`: Spotify (URI/open.play/Short-Hosts spotify.link/spotify.app.link/spoti.fi), Apple Music (music.apple.com, Storefront, `i=`/`pl.`-Parameter). Resolver: oeffentliche Metadaten ohne Account (Spotify Embed-Seite, iTunes lookup max 1MiB), Matching gegen YT-Music-Suche (`bestTrackMatch`). Test: ExternalMusicLinkTest. **KEINE Tests** fuer Resolver.

## Updates (`shared/update/`)

- `LatestRelease.kt`: GitHub `/releases/latest`; `ReleaseVersion.kt`: Semver-Parser/Comparator inkl. Prerelease+Build-Metadata; `NightlyUpdate.kt`: Tag `nightly`, **Asset-Digest-Vergleich**, Channel-Logik. **KEINE Signaturpruefung** im shared Code erkennbar. **KEINE Tests**. Desktop-Details siehe `desktop.md`.

## Remote API (`shared/remoteapi/`)

- HTTP-Server (Ktor CIO JVM), Default-Port **8765**, Basis `/api/v1`, MCP unter `/mcp`, Body-Limit 4MiB. Auth: Bearer-Token, nur **SHA-256-Hash** in Settings `remoteApiClients` (max 20 Clients, constant-time Vergleich); **Origin-Header generell abgelehnt** (DNS-Rebinding-Schutz); Nicht-Loopback nur bei `allowNetwork`.
- **~37 Operationen** (search_songs, Playlisten-CRUD, library, like_songs, history, stats, lyrics, play/playback_control/now_playing, sleep_timer, radio, Queue-Ops, Downloads, settings) je mit JSON-Schema + ApiEffect; **MCP-Adapter** JSON-RPC 2.0 (initialize/ping/tools/list/tools/call, Protokollversionen 2025-06-18/2025-03-26/2024-11-05).
- Tests: RemoteApiServerTest. **KEINE** fuer McpAdapter/ApiClientStore/RemoteApiService.

## Risiken

1. Listen-Together-Protobuf: .proto-Quellen im leeren Submodule → aus `PortableMessageCodec.kt` + Test-Hex-Vektoren rekonstruieren (prost oder handgerollt); byte-identisch bleiben.
2. Device-Connect-Krypto hoechster Anspruch: eigene HKDF-Variante exakt nachbauen, constant-time Vergleiche, kanonisches Base64, AAD-Format, SAS; Bestands-Peers muessen pairing-faehig bleiben. Rust: p256, aes-gcm, hmac/sha2, subtle.
3. Discord: User-Token-Gateway (ToS-Risiko), PKCE-Redirect `metrolist-auth://` braucht weiter URL-Scheme-Registrierung.
4. Viele Settings-Keys mit eigenen Formaten migrieren (`listenTogetherDesktopSession` `"\n---\n"`, `deviceConnectPairedDevices`-JSON, `remoteApiClients`).
5. Testluecken: Scrobbling/Discord/Updates/RemoteAPI/Pairing — Golden-Tests vor Rewrite schreiben.
6. Zeitquellen: Monotonic vs. Wall-Clock klar trennen (Instant vs. SystemTime).
