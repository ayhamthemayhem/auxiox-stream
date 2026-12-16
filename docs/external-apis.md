# External APIs

Spec §0 rule 3: each endpoint and limit Auxiox relies on is checked against the provider's
current documentation, and the checked value is recorded here with the date. Recheck an entry
when the code that uses it changes.

"Observed" marks a value seen in a live response when the documentation could not be read
(some provider sites refuse automated readers). Treat observed values as weaker than
documented ones and recheck them when the documentation is reachable.

| Service | Used for | Limit Auxiox keeps to | Key |
|---|---|---|---|
| GitHub | self-update | ~4 requests a day | optional token |
| MusicBrainz | identity, structure, credits | 1 request/s | none |
| Cover Art Archive | album art | 1 request/s (own limiter, same pace as MusicBrainz) | none |
| Discogs | extra credits, vinyl/CD details | 1 request/s, and the window the headers report | **required** |
| AcoustID | fingerprint lookups | 3 requests/s | application key + user key |
| Wikidata / Wikipedia / Commons | descriptions, artist photos | one request at a time | none |
| Last.fm | listener counts, tags | 2 requests/s average | user's key (Pro account) |
| ListenBrainz | popularity | 1 request/s | none for reads |

## MusicBrainz (metadata, M2)

Checked 2026-12-16. Base URL `https://musicbrainz.org/ws/2` (`metadata.musicbrainz_base_url`).

| What | Value | Source |
|---|---|---|
| Rate limit | per source IP "(on average) 1 request per second". Above that, **all** requests get `503` until the rate drops. A global limit of 300 requests/s also returns `503`. | [Rate limiting](https://musicbrainz.org/doc/MusicBrainz_API/Rate_Limiting) |
| Throttled answer (observed) | `503` with `retry-after: 1` and `x-ratelimit-zone: global`, body `{"error": "The MusicBrainz web server is currently busy. Please try again later."}`. Normal answers carry `x-ratelimit-limit`, `x-ratelimit-remaining`, `x-ratelimit-reset`. On 2026-12-16 several global 503s happened in a row. Auxiox honours `Retry-After` and retries with backoff. | live response |
| User-Agent | required, "Application name/<version> ( contact-url )". Auxiox sends `Auxiox/<version> ( <server.contact_url> )`. Anonymous agents (blank, Java, Python-urllib, …) are throttled. | same |
| Scheduling | "Please refrain from having your applications wake up at a certain time of the day", and do not poll for changes. Auxiox spreads metadata refreshes randomly and refreshes only after the cache TTL (30 days). | same |
| JSON | `Accept: application/json` or `fmt=json` | [MusicBrainz API](https://musicbrainz.org/doc/MusicBrainz_API) |
| Release lookup | `/release/{mbid}?inc=artist-credits+labels+recordings+release-groups+media+isrcs+artist-rels+recording-rels+work-rels+recording-level-rels+work-level-rels+place-rels+url-rels+label-rels+release-group-rels+release-group-level-rels+genres+annotation`. `recording-level-rels` and `work-level-rels` "just act as switches": the relationship types still have to be requested. This combination was accepted (observed, 337 KB for a 12-track vinyl release). | same |
| URL lookup | `/url?resource=<url>` (several `resource` allowed), for finding the MusicBrainz entity of a Discogs URL | same |
| Search | `/release?query=<Lucene query>&limit=…`. Results carry `score` (0–100). | [Search](https://musicbrainz.org/doc/MusicBrainz_API/Search) |
| Data licence | core data CC0; supplementary data (annotations, …) CC BY-NC-SA 3.0. Cover art is not part of it. | [Data licence](https://musicbrainz.org/doc/About/Data_License) |
| Various Artists | `89ad4ac3-39f7-470e-963a-56509c546377`, "used only for compilation-type releases" | [Special purpose artists](https://musicbrainz.org/doc/Style/Unknown_and_untitled/Special_purpose_artist) |

## Cover Art Archive (M2)

Checked 2026-12-16. Base URL `https://coverartarchive.org`. [API](https://musicbrainz.org/doc/Cover_Art_Archive/API)

- `GET /release/{mbid}/` and `/release-group/{mbid}/`: JSON `images[]` with `types`, `front`, `back`, `image`, `approved`, `id`, `comment`, `thumbnails` (`250`, `500`, `1200`; `small`/`large` are deprecated aliases).
- Image URLs answer `307` with a `Location` on archive.org; the client follows redirects.
- Rate limit: the page says "There are currently no rate limiting rules in place" but lists `503` "if the user has exceeded their rate limit" for every endpoint. Auxiox treats a 503 like MusicBrainz's and paces Cover Art Archive with its own limiter at 1 request/s, separate from MusicBrainz's.

## Discogs (M2)

Checked 2026-12-16. Base URL `https://api.discogs.com`. **The developer documentation and API terms
could not be read** (the site answers automated readers with a bot challenge); everything below is observed.

- `GET /releases/{id}` without a token answers `401` `{"message":"You must authenticate to access this resource."}`. Discogs features therefore need `metadata.discogs_token` (a personal access token, sent as `Authorization: Discogs token=<token>`), as the spec already says.
- Without a token the headers report `x-discogs-ratelimit: 25`, plus `x-discogs-ratelimit-remaining` and `x-discogs-ratelimit-used`. Auxiox reads these headers and waits when `remaining` reaches 0; with a token Discogs has long documented 60 requests a minute.
- Response fields used: `extraartists[]` (`name`, `anv`, `role`, `tracks`, `id`), `tracklist[]` (`position`, `type_`, `title`, `duration`, `extraartists`, `artists`), `formats[]` (`name`, `qty`, `descriptions`, `text`), `identifiers[]` (`type`, `value`, `description`; "Matrix / Runout", "Barcode"), `labels[]` (`name`, `catno`, `id`), `notes`, `master_id`. Recheck against a real response once a token is configured.
- Attribution: Discogs' API terms require attribution; the album page shows "Data from Discogs" with a link to the release on discogs.com wherever Discogs data is shown. Recheck the exact wording when the terms page is reachable.

## AcoustID (M2)

Checked 2026-12-16. Base URL `https://api.acoustid.org/v2`. [Web service](https://acoustid.org/webservice)

- `GET` or `POST /lookup` with `duration`, `fingerprint`, `meta=recordings+releaseids+compress` (others: `recordingids`, `releases`, `releasegroups`, `releasegroupids`, `tracks`, `usermeta`, `sources`, `isrcs`).
- "Do not make more than 3 requests per second per user"; refusals are `429` with error code 14 `too_many_requests`.
- **Two keys.** The *application key* "belongs to you as the developer: register your application to get it, and ship it with your application". The *user key* belongs to the person running it: "Lookups may include one, and from 1 January 2027 they require one". Without it a lookup fails with error code 21 `user_key_required`. Keys go in the headers `Acoustid-App-Key` and `Acoustid-User-Key` ("Prefer the headers"). See [decisions/0004](decisions/0004-acoustid-keys.md).
- "This service is provided for free for non-commercial use only."

## Wikipedia, Wikidata, Wikimedia Commons (M2)

Checked 2026-12-16.

- `https://{lang}.wikipedia.org/api/rest_v1/page/summary/{title}` works (fields `title`, `extract`, `wikibase_item`, `thumbnail`, `content_urls`). No deprecation notice for this endpoint was found ([REST API](https://www.mediawiki.org/wiki/Wikimedia_REST_API)).
- `https://www.wikidata.org/wiki/Special:EntityData/{Q}.json`: `sitelinks` give the Wikipedia title per language; property `P18` is the Commons image.
- Commons image credits: `action=query&prop=imageinfo&iiprop=url|extmetadata`; `extmetadata` has `Artist`, `LicenseShortName`, `LicenseUrl`, `Attribution`, `AttributionRequired`, `Credit` ([CommonsMetadata](https://www.mediawiki.org/wiki/Extension:CommonsMetadata)); "for multi-licensed images, these values are currently unreliable".
- Etiquette: a User-Agent of the form "clientname/version (contact information)"; "There is no hard speed limit on read requests"; make requests "in series rather than in parallel" ([API:Etiquette](https://www.mediawiki.org/wiki/API:Etiquette)).
- Licence: Wikipedia text is CC BY-SA; attribution is a link to the page and a link to the licence, and changes must be indicated ([Reusing Wikipedia content](https://en.wikipedia.org/wiki/Wikipedia:Reusing_Wikipedia_content)). Commons files carry their own licences.

## Last.fm (M2, optional)

Checked 2026-12-16. [API terms](https://www.last.fm/api/tos) (the method documentation could not be read).

- "your API requests must not exceed an average of two requests per second over any rolling five-minute period and no more than 50,000 requests per calendar month".
- Use other than scrobbling requires "an active Pro account"; the terms cover "small, non-commercial, personal projects only".
- "You agree to use one of the logos saying "powered by AudioScrobbler and Last.fm", such button linking back to Last.fm."
- Off unless the admin sets `metadata.lastfm_api_key`.

## ListenBrainz (M2, optional)

Checked 2026-12-16. Base URL `https://api.listenbrainz.org`. [API](https://listenbrainz.readthedocs.io/en/latest/users/api/)

- "each of their client applications never make more than ONE call per second"; headers `X-RateLimit-Limit`, `X-RateLimit-Remaining`, `X-RateLimit-Reset-In`; `429` when exceeded.
- User-Agent "Application name/<version> ( contact-url )".
- Popularity ([popularity](https://listenbrainz.readthedocs.io/en/latest/users/api/popularity.html)): `POST /1/popularity/release-group` (`release_group_mbids`), `POST /1/popularity/recording` (`recording_mbids`), `POST /1/popularity/artist` (`artist_mbids`), `GET /1/popularity/top-release-groups-for-artist/{mbid}`. Unknown items return null counts.

## GitHub REST API (self-update)

Used by `crates/auxiox-server/src/update.rs`. Checked 2026-12-15.

| What | Value | Source |
|---|---|---|
| Latest release | `GET /repos/{owner}/{repo}/releases/latest` returns "the most recent non-prerelease, non-draft release, sorted by the `created_at` attribute". Documented answers are 200 and 404. Auxiox treats 404 as "no release yet". | [Releases](https://docs.github.com/en/rest/releases/releases#get-the-latest-release) |
| List releases (prereleases on) | `GET /repos/{owner}/{repo}/releases?per_page=20`. `per_page` max 100, default 30. Drafts are listed only for users with push access; Auxiox skips drafts anyway. | [Releases](https://docs.github.com/en/rest/releases/releases#list-releases) |
| Asset download, public repository | the asset's `browser_download_url` (`https://github.com/{owner}/{repo}/releases/download/{tag}/{name}`). The rate-limit page does not say whether these downloads count against the API limit. Auxiox makes one such download per file. | [Release assets](https://docs.github.com/en/rest/releases/assets) |
| Asset download, private repository | `GET /repos/{owner}/{repo}/releases/assets/{asset_id}` with `Accept: application/octet-stream`. "API clients should handle both a 200 or 302 response." reqwest follows the redirect and drops the `Authorization` header when the redirect goes to another host. | [Release assets](https://docs.github.com/en/rest/releases/assets#get-a-release-asset) |
| Token permission (private repository) | fine-grained personal access token with repository permission **Contents: read**. All three endpoints above are listed under Contents. | [Fine-grained token permissions](https://docs.github.com/en/rest/authentication/permissions-required-for-fine-grained-personal-access-tokens) |
| Rate limit without a token | 60 requests per hour, per originating IP address | [Rate limits](https://docs.github.com/en/rest/using-the-rest-api/rate-limits-for-the-rest-api) |
| Rate limit with a personal access token | 5,000 requests per hour | same |
| Secondary limits | include "no more than 900 points per minute" for REST endpoints; when `retry-after` is present, wait that many seconds | same |
| API version header | `X-GitHub-Api-Version: 2022-11-28`. This is still supported, and requests without the header get it by default. Its end of support is **10 March 2028**; the newest version is 2026-03-10. Requesting an unsupported version returns `410 Gone`. | [API versions](https://docs.github.com/en/rest/about-the-rest-api/api-versions) |
| User-Agent | required: "Requests with no User-Agent header will be rejected". Auxiox sends `Auxiox/<version> ( <server.contact_url> )`. | [Getting started](https://docs.github.com/en/rest/using-the-rest-api/getting-started-with-the-rest-api) |

How much of the budget Auxiox uses: one request per check (launch, then every
`update.check_interval`, default 6 h), plus a check when an admin presses "Check now". With
the default that is about 4 requests a day per server. That stays far under 60 an hour,
including for several servers behind one IP address. Downloads go to `browser_download_url`
unless a token is set.

When GitHub answers 403 or 429 with `x-ratelimit-remaining: 0`, the status shows a
rate-limit message. The next periodic check tries again; there is no faster retry.

**Before 10 March 2028:** move `X-GitHub-Api-Version` to a supported version and recheck the
response fields Auxiox reads: `tag_name`, `html_url`, `body`, `draft`, `prerelease`,
`assets[].name`, `assets[].url` and `assets[].browser_download_url`.
