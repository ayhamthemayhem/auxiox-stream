# 0002 — Set the `Secure` cookie flag only for HTTPS requests by default

- Status: accepted
- Date: 2026-12-15
- Requirements: AUTH-003, TS-001, TS-002

## Context

AUTH-003 says the browser session token lives in an `HttpOnly; Secure; SameSite=Strict`
cookie. TS-001 makes `127.0.0.1:8420` over plain HTTP the default bind, with HTTPS added by
`tailscale serve` or another reverse proxy.

Browsers drop a `Secure` cookie set over plain HTTP, except on `localhost` in some browsers.
With `Secure` always on, three common setups could not sign in at all: first setup on
`http://127.0.0.1:8420`, a LAN address (TS-006), and Safari on `localhost`.

## Decision

`server.cookie_secure` has two values:

- `"auto"` (default): the session and CSRF cookies get `Secure` when the request reached Auxiox
  over HTTPS, which means the proxy sent `X-Forwarded-Proto: https`. Over plain HTTP they are
  `HttpOnly; SameSite=Strict` without `Secure`.
- `"always"`: always `Secure`, as AUTH-003 says. Use it when every client goes through HTTPS.

`HttpOnly` and `SameSite=Strict` are always set, and the CSRF double-submit check is always on.

Tailscale Serve's documentation does not list the forwarded headers it adds. Its source code
does set `X-Forwarded-Proto`, `X-Forwarded-For` and `X-Forwarded-Host`
(`addProxyForwardedHeaders` in `ipn/ipnlocal/serve.go`, checked 2026-12-15). Caddy, nginx
(when configured) and Traefik set `X-Forwarded-Proto` too.

## Consequences

- Every documented HTTPS setup gets `Secure` cookies with no extra configuration.
- A plain-HTTP session cookie can be read by anyone who can see the network traffic. That is
  the same exposure as the HTTP request itself, and the default bind is the loopback interface.
  `docs/remote-access.md` recommends the `*.ts.net` HTTPS address everywhere (TS-002).
- A client that sends `X-Forwarded-Proto: https` over plain HTTP only gets a cookie that its
  own browser then refuses to send back. Trusting the header therefore cannot weaken a session.
- If a later Tailscale release stopped sending the header, cookies behind Tailscale Serve would
  silently lose `Secure`. `"always"` avoids depending on that.
