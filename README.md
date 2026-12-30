# Porchside

Your files, movies and terminals from all your devices, in one place.
Self-hosted, and works with [Headscale](https://github.com/juanfont/headscale).

> [!WARNING]
> Porchside is at a very early stage. It holds SSH access to your devices, so
> only try it with devices and files you can afford to lose.

## What it does

- Shows every device as a card. Drop a file on one to send it there
- Browses, previews and moves files between macOS, Windows and Linux devices
- Opens a terminal on any device from the browser
- Turns movie folders on any device into one library, with SRT subtitles
- Gives each person their own access, down to a single folder
- Lets AI assistants read the same information over MCP

Porchside is installed once, on one computer. The other devices only need an
SSH server, which macOS, Windows and Linux already include. Movies pass through
the computer that runs Porchside, so one that is always on at home works best.

## Install

You need [Docker](https://docs.docker.com/get-started/get-docker/) with
Compose 2.23.1 or newer.

```sh
git clone https://github.com/porchside/porchside
cd porchside/deploy
./install.sh
```

It asks one or two questions, starts Porchside and shows a link to finish in
the browser. It builds Porchside the first time, which can take ten minutes or
more on a small computer.

**Which answer to choose**

1. **Set up a private network for me.** Reaches your devices from anywhere. It
   also runs Headscale, a relay and automatic https. You need a name that points
   to this computer ([DuckDNS](https://www.duckdns.org) has free ones), and your
   router has to send ports 80 and 443 (tcp) and 3478 (udp) to it. If your
   internet provider doesn't allow that, use a small cloud server.
2. **They're on my home network, or this computer already uses Headscale or
   Tailscale.** Only runs Porchside. Nothing to set up on your router.

On Windows, or if you prefer to do it by hand, run `docker compose up -d` in the
`deploy` folder and find the link with `docker compose logs porchside`.

Later, in the `deploy` folder:

- **Update:** `git pull`, then `docker compose up -d --build`
- **Back up:** the Docker volume `porchside_data`, and with a private network
  also `porchside_headscale`
- **Forgot your password:**
  `docker compose exec porchside porchside reset-password "Your name"`

## Settings

Nothing here is required. Put settings in `deploy/.env`, and run
`docker compose up -d` again. The installer keeps what you add.

| Setting | What it does | Usual value |
| --- | --- | --- |
| `PORCHSIDE_PORT` | Port on this computer (without a private network) | `8080` |
| `PORCHSIDE_URL` | Address people open. Set it if you use your own reverse proxy | |
| `PORCHSIDE_CONVERSIONS` | Videos that may be converted at the same time | `2` |
| `PORCHSIDE_LOG` | How much is logged, such as `debug` | `info` |

To add computers to a Headscale you already run (without a private network):

| Setting | What it does |
| --- | --- |
| `PORCHSIDE_HEADSCALE_URL` | Its address |
| `PORCHSIDE_HEADSCALE_KEY` | A key from `headscale apikeys create` |
| `PORCHSIDE_HEADSCALE_USER` | The Headscale user that new computers belong to |

With the private network from the installer:

| Setting | What it does | Usual value |
| --- | --- | --- |
| `DOMAIN` | The name that points to this computer | |
| `HTTP_PORT`, `HTTPS_PORT` | Ports that Caddy uses | `80`, `443` |
| `NETWORK_IPV4`, `NETWORK_IPV6` | Addresses that devices get | `100.64.0.0/10`, `fd7a:115c:a1e0::/48` |
| `NETWORK_DOMAIN` | Ending of device names on the network | `porch.internal` |
| `RELAY` | `false` turns off your own relay | `true` |
| `RELAY_LIST` | Extra relays. Leave it empty to only use your own | Tailscale's |
| `CADDY_TLS` | Caddy's `tls` line, such as `tls you@example.com` | |
| `HEADSCALE_VERSION`, `TAILSCALE_VERSION`, `CADDY_VERSION` | Versions to run | |

For anything else, add your own `compose.override.yaml` and list both files in
`COMPOSE_FILE`.

## Good to know

- Porchside makes its own SSH key when it first starts. A device's password is
  used once, to add that key, and isn't saved.
- It remembers each device's identity, and refuses to connect if it changes.
- Someone with terminal access to a device can do anything its SSH user can. So
  can someone who may change its files, unless you limit them to a folder.
- Without a private network, Porchside uses plain http. That is fine at home,
  but put it behind a reverse proxy with https before opening it to the internet.
- Videos that a browser can't play are converted while you watch, which needs a
  reasonably fast computer. On iPhones that needs iOS 17.1 or newer, and nobody
  has tried it there yet.

## Contributing

We are not accepting contributions yet, while the foundations are still changing.

## Licence

Porchside is licensed under the [GNU AGPL v3.0](LICENSE).
Porchside is an independent project and is not affiliated with Headscale or Tailscale.
