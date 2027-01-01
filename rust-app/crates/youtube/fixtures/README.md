# Innertube-Fixtures (anonym captured)

Real anonymous `WEB_REMIX` responses captured from `https://music.youtube.com/youtubei/v1/`
on **2027-01-01** for parser verification. No cookies, no auth headers, no visitor data
were sent; the public web client config was taken from the `ytcfg` of
`https://music.youtube.com/` the same day:

- `INNERTUBE_API_KEY`: public web client key (same category as the committed
  `CLIENT_VERSION_WEB_REMIX` in `crates/youtube/src/client.rs`; not a secret)
- `INNERTUBE_CLIENT_VERSION`: `1.20261213.16.00` (newer than the committed constant)
- Request context: `clientName=WEB_REMIX`, `hl=en`, `gl=US`
- Headers: browser `User-Agent`, `Content-Type: application/json`,
  `Origin: https://music.youtube.com`

| File | Endpoint | Request | Content |
|---|---|---|---|
| `search-daft-punk.json` | `/search` | `query="Daft Punk"` | `tabbedSearchResultsRenderer` with 32 `musicResponsiveListItemRenderer` results |
| `browse-home.json` | `/browse` | `browseId="FEmusic_home"` | `singleColumnBrowseResultsRenderer` with 3 `musicCarouselShelfRenderer` carousels (28 `musicTwoRowItemRenderer` items) |
| `player-anon.json` | `/player` | `videoId` taken from the search fixture | Anonymous state: `playabilityStatus=UNPLAYABLE` ("The page needs to be reloaded"), `videoDetails` present, **no `streamingData`** (PoToken required) — documents why anonymous streaming parsers are blocked |

Live content note: these are snapshots of live anonymous responses; YouTube changes
renderer structures over time. Parsers verified against them can break when the
upstream structure changes — re-capture and re-verify when that happens.
Responses contain no personal data (anonymous session, no cookies).
