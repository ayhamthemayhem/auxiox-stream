# External APIs

Spec §0 rule 3: each endpoint and limit Auxiox relies on is checked against the provider's
current documentation, and the checked value is recorded here with the date. Recheck an entry
when the code that uses it changes.

M1 talks to one external service: GitHub, for self-updates. The metadata providers
(MusicBrainz, Discogs, AcoustID, Cover Art Archive, Wikipedia/Wikidata, Last.fm, ListenBrainz)
arrive with M2 and get their entries then.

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
