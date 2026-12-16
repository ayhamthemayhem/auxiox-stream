# Remote access with Tailscale

Auxiox listens on `127.0.0.1:8420` by default (TS-001), so nothing else on the network can
reach it. To use it from phones, laptops and anywhere away from home, put
[Tailscale Serve](https://tailscale.com/kb/1312/serve) in front of it. Serve gives the server
an HTTPS address on your tailnet, such as `https://music.your-tailnet.ts.net`, with a valid
certificate. No ports are opened on your router, and only devices signed in to your tailnet
can connect.

This guide covers the basic setup. Mapping Tailscale identities to Auxiox users
(`auth.trust_tailscale_headers`, TS-003) and the iOS notes come with milestone M4.

> Do not use Tailscale Funnel with Auxiox. Funnel publishes a service on the public internet,
> and Auxiox v1 is not built for that (TS-004).

## Before you start

1. Install Tailscale on the computer that runs Auxiox and sign in.
2. In the [admin console](https://login.tailscale.com/admin/dns), enable **MagicDNS** and
   **HTTPS certificates**. Serve needs both. If HTTPS is off, `tailscale serve` prints a link
   that enables it.
3. Install Tailscale on each phone and computer that will use Auxiox, and sign in to the same
   tailnet.

## Linux

```sh
curl -fsSL https://tailscale.com/install.sh | sh   # or your distribution's package
sudo tailscale up
sudo tailscale serve --bg 8420
```

`--bg` keeps the proxy running across reboots until you turn it off. `8420` is shorthand
for `http://127.0.0.1:8420`.

## macOS

Install Tailscale from the Mac App Store or from
[tailscale.com/download](https://tailscale.com/download) and sign in. Then, in Terminal:

```sh
tailscale serve --bg 8420
```

If the `tailscale` command is not found, see Tailscale's
[CLI page](https://tailscale.com/kb/1080/cli) for how to enable it with the Mac app.

## Windows

Install Tailscale from [tailscale.com/download](https://tailscale.com/download) and sign in.
Then, in a terminal opened **as Administrator**:

```powershell
tailscale serve --bg 8420
```

## Docker

Run Tailscale as a second container that shares its network namespace with Auxiox. Auxiox
then sees the proxy at `127.0.0.1`, and only the tailnet can reach it.

`compose.yaml`:

```yaml
services:
  tailscale:
    image: tailscale/tailscale:latest
    hostname: music
    environment:
      - TS_AUTHKEY=tskey-auth-...        # an auth key from the admin console
      - TS_HOSTNAME=music                # https://music.<your-tailnet>.ts.net
      - TS_STATE_DIR=/var/lib/tailscale
      - TS_SERVE_CONFIG=/config/serve.json
    volumes:
      - ./tailscale/state:/var/lib/tailscale
      - ./tailscale/config:/config       # a folder, not a single file
    restart: unless-stopped

  auxiox:
    image: ghcr.io/OWNER/REPOSITORY:latest
    network_mode: service:tailscale      # share the tailscale container's network
    depends_on: [tailscale]
    volumes:
      - ./auxiox-data:/data
      - /path/to/music:/music:ro
    restart: unless-stopped
```

`tailscale/config/serve.json`:

```json
{
  "TCP": { "443": { "HTTPS": true } },
  "Web": {
    "${TS_CERT_DOMAIN}:443": {
      "Handlers": { "/": { "Proxy": "http://127.0.0.1:8420" } }
    }
  },
  "AllowFunnel": { "${TS_CERT_DOMAIN}:443": false }
}
```

The container replaces `${TS_CERT_DOMAIN}` with its own `*.ts.net` name. Do not publish port
8420 with `ports:`; the tailnet address is the way in. The Tailscale container uses userspace
networking by default and needs no extra privileges. To use kernel networking instead, see
Tailscale's [Docker parameters](https://tailscale.com/docs/features/containers/docker/docker-params).

The Docker image updates by pulling, not by itself (see [updates.md](updates.md)).

## Check it

```sh
tailscale serve status
```

It lists the HTTPS address. Open it on a phone with Tailscale running, create the first
account, and install the app from the browser ("Add to Home Screen" on iOS and Android,
the install icon in the address bar in desktop Chrome and Edge).

Then add the address to the configuration. M1 does not use it yet. Later milestones use it
for links that leave the browser, such as signed stream URLs for speakers:

```toml
[server]
public_url = "https://music.your-tailnet.ts.net"
```

To turn the proxy off, run `tailscale serve --https=443 off`; `tailscale serve reset` clears
every Serve setting.

## Use the HTTPS address at home too

Use the `*.ts.net` address on your home network as well (TS-002), and install the app from it.
A browser keeps installed apps, sign-ins and offline downloads separately for each address.
If you use `http://192.168.1.10:8420` at home and the `ts.net` address away, you have two
separate apps. Plain HTTP also cannot run the service worker, which the PWA needs to install
and to work offline. With Tailscale running, the `ts.net` address takes a direct route on
the home network.

## Cookies and HTTPS

Tailscale Serve tells Auxiox that the request came over HTTPS (`X-Forwarded-Proto`), and with
the default `server.cookie_secure = "auto"` Auxiox then marks its session cookies `Secure`.
If every client uses the HTTPS address, `cookie_secure = "always"` is stricter. See
[decisions/0002](decisions/0002-secure-cookie-over-https.md).

## What does not cross the tailnet

Local discovery (mDNS, SSDP, Squeezebox broadcasts) works only on the home network (TS-005).
Speakers and players at home show up in Auxiox and can be controlled from anywhere through
the server. A browser away from home plays only to itself. (Zones arrive in M5.)
