# 0004 — AcoustID needs an application key and a user key

- Status: accepted
- Date: 2026-12-16
- Requirements: §3 (`metadata.acoustid_api_key`), §5 source table (AcoustID row), MATCH step 4 (§6.4), CFG-001, CFG-002

## Context

The spec has one AcoustID setting, `acoustid_api_key`. The AcoustID web service documentation
(checked 2026-12-16, see [external-apis.md](../external-apis.md#acoustid-m2)) now describes two keys:

- The **application key** "belongs to you as the developer: register your application to get
  it, and ship it with your application".
- The **user key** belongs to the person running the application. "Lookups may include one,
  and from 1 January 2027 they require one". Without it a lookup fails with error code 21
  `user_key_required`.

Both go in request headers (`Acoustid-App-Key`, `Acoustid-User-Key`). The service is free for
non-commercial use only. Auxiox is self-hosted: the person running it is also its admin.

## Decision

- `metadata.acoustid_api_key` keeps its name and holds the **application key**. When it is
  empty, Auxiox uses the key built into the binary, if the build had one: the release workflow
  passes the repository secret `ACOUSTID_APP_KEY` to the build as the compile-time variable
  `AUXIOX_ACOUSTID_APP_KEY`. Local builds have none.
- A new setting, `metadata.acoustid_user_key`, holds the **user key**. Each admin gets their own
  from their AcoustID account page. Like the other secrets it can be set in the config file, an
  environment variable or the admin UI (CFG-002).
- Fingerprint lookups (matching step 4) run only when both keys are known. Without them the
  matcher skips the step, says so in the candidate explanation ("fingerprints: AcoustID keys
  not configured"), and everything else works. This keeps CFG-001: no setting is required.
- If AcoustID answers error 21 or an invalid-key error anyway, the client logs it once, marks
  AcoustID as unavailable in the admin "Sources" panel with the error text, and stops calling
  it until the keys change.

## Consequences

- Each admin has to create an AcoustID account to get fingerprint matching. The admin UI's
  Sources panel links to the page where the user key is shown.
- A spec setting now has a second, related setting. `auxiox.example.toml` documents both.
- The shipped application key is not a secret from the binary's users (AcoustID expects it to
  ship with the application), but it is kept out of the repository so forks register their own.
- Until the repository has the `ACOUSTID_APP_KEY` secret, every admin must also set
  `acoustid_api_key` themselves.
