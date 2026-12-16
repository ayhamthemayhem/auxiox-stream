# Real recorded responses

Responses recorded from the live services on 2026-12-16, used to test the response parsers
against real data (spec §13.1: no live API calls in CI). Each file is one exchange:

```json
{ "request": { "method": "GET", "url": "…" },
  "recorded_at": "2026-12-16",
  "response": { "status": 200, "headers": { … }, "body": … } }
```

- `musicbrainz/`: MusicBrainz core data is CC0 ([data licence](https://musicbrainz.org/doc/About/Data_License)).
  Annotations (CC BY-NC-SA) were removed. `busy-503.json` is the throttling answer MusicBrainz
  gave repeatedly while these were recorded.

Re-record a file by repeating its request with a `User-Agent` that names Auxiox and a contact
URL, at most one request per second.
