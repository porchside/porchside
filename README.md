# Porchside

Your files, movies and terminals from all your devices, in one place.
Self-hosted, and works with [Headscale](https://github.com/juanfont/headscale).

<p align="center">
  <a href="docs/pictures/demo.mp4"><img src="docs/pictures/demo.webp" width="900" alt="Opening photos on a server, playing a movie with subtitles, running a command in the terminal, and typing on the server's own screen"></a>
  <br>
  <sub>Porchside with made-up devices. <a href="docs/pictures/demo.mp4">Watch it as a video</a></sub>
</p>

> [!WARNING]
> Porchside is new. It is tested automatically on Linux, macOS and Windows, and
> with simulated phones and TVs, but nobody has used it at home for long yet, and
> no outside expert has checked its security. It holds SSH access
> to your devices, so keep backups of files you can't afford to lose.

## What it does

- Shows every device as a card. Drop a file on one to send it there
- Browses, previews and moves files and whole folders between your browser and
  macOS, Windows and Linux devices
- Opens a terminal on any device from the browser
- Shows the screen of a Mac, PC or Linux computer, to work on it from anywhere
- Turns movie folders on any device into one library, with subtitles from SRT
  files or from inside the videos
- Gives each person their own access, down to a single folder
- Has native apps for iPhone, iPad, Apple TV, and Android's phones, tablets and TVs
- Lets AI assistants read the same information over MCP

Screens and the apps are finished in the code, but aren't in a release yet.
[More about screens](docs/screens.md), and [about the apps](docs/apps.md).

<table>
  <tr>
    <td width="50%"><b>Devices</b><br><picture><source media="(prefers-color-scheme: dark)" srcset="docs/pictures/devices-dark.webp"><img src="docs/pictures/devices-light.webp" alt="Every device as a card, in groups, with buttons for files, terminal and movies"></picture></td>
    <td width="50%"><b>Files</b><br><picture><source media="(prefers-color-scheme: dark)" srcset="docs/pictures/files-dark.webp"><img src="docs/pictures/files-light.webp" alt="A folder of photos on a server, shown as a grid"></picture></td>
  </tr>
  <tr>
    <td width="50%"><b>Movies</b><br><picture><source media="(prefers-color-scheme: dark)" srcset="docs/pictures/movies-dark.webp"><img src="docs/pictures/movies-light.webp" alt="Movies and shows from all devices, with the ones to carry on watching first"></picture></td>
    <td width="50%"><b>Player</b><br><img src="docs/pictures/player.webp" alt="A movie playing in the browser with subtitles"></td>
  </tr>
  <tr>
    <td width="50%"><b>Terminal</b><br><img src="docs/pictures/terminal.webp" alt="A terminal on a server, running htop"></td>
    <td width="50%"><b>Screen</b><br><img src="docs/pictures/screen.webp" alt="The desktop of a Linux computer in the browser, with a text file and a folder of photos open"></td>
  </tr>
</table>

**On a phone**, in the browser, with nothing to install:

<p align="center"><img src="docs/pictures/phones.webp" width="900" alt="Devices, files, movies and the terminal on a phone"></p>

## The apps

Native apps do the same on phones, tablets and TVs, all with your own Porchside.
On a TV you sign in with your phone, and the remote moves the pointer on another
computer's screen. [What works where, and how to build them](docs/apps.md)

<p align="center"><img src="docs/pictures/apps-phones.webp" width="900" alt="Devices, movies, files and the terminal in the apps for iPhone and Android"></p>

<table>
  <tr>
    <td width="50%"><b>Apple TV</b><br><img src="docs/pictures/apps-apple-tv.webp" alt="Movies on an Apple TV, with the ones to carry on watching first"></td>
    <td width="50%"><b>Android TV</b><br><img src="docs/pictures/apps-android-tv.webp" alt="Every device as a card on an Android TV"></td>
  </tr>
  <tr>
    <td width="50%"><b>iPad</b><br><img src="docs/pictures/apps-tablet.webp" alt="The screen of a Mac on an iPad"></td>
    <td width="50%"><b>With only the remote</b><br><img src="docs/pictures/apps-tour.webp" alt="Going through the devices and starting a movie on a TV"></td>
  </tr>
</table>

Porchside is installed once, on one computer. The other devices only need an
SSH server, which macOS, Windows and Linux already include. Movies pass through
the computer that runs Porchside, so one that is always on at home works best.

## Install

You need [Docker](https://docs.docker.com/get-started/get-docker/) with
Compose 2.23.1 or newer.

```sh
curl -fsSL https://github.com/porchside/porchside/releases/latest/download/porchside.tar.gz | tar xz
cd porchside
./install.sh
```

It asks one or two questions, starts Porchside and shows a link to finish in
the browser. Keep the `porchside` folder, because your settings are in it.

It works on computers with Intel, AMD and 64-bit ARM processors, such as a
Raspberry Pi 4 or newer. On Windows, run these commands inside
[WSL](https://learn.microsoft.com/windows/wsl/install).

**Which answer to choose**

1. **Set up a private network for me.** Reaches your devices from anywhere. It
   also runs Headscale, a relay and automatic https. You need a name that points
   to this computer ([DuckDNS](https://www.duckdns.org) has free ones), and your
   router has to send ports 80 and 443 (tcp) and 3478 (udp) to it. If your
   internet provider doesn't allow that, use a small cloud server.
2. **They're on my home network, or this computer already uses Headscale or
   Tailscale.** Only runs Porchside. Nothing to set up on your router.

To do it by hand, read the first lines of `compose.yaml` or
`compose.headscale.yaml`.

## Look after it

Run these in the `porchside` folder.

| | |
| --- | --- |
| Back up | `./backup.sh`, or `./backup.sh /some/folder` |
| Put a backup back | `./restore.sh backups/porchside-….tar.gz` |
| Update | `./update.sh`, which makes a backup first |
| Forgot your password | `docker compose exec porchside porchside reset-password "Your name"` |
| See what is wrong | `docker compose logs` |

A backup has your settings, people, devices and private network in it, but not
your movies and files. **It also has the key to all your devices**, so keep it
where only you can open it.

**Move to a new computer:** make a backup and run `docker compose down` on the
old one. Then unpack Porchside on the new one and run `restore.sh` instead of
`install.sh`. With a private network, your name and router have to point to the
new computer afterwards.

**Go back after an update:** the files from before are in the folder `before`.
Run `cp before/* .` and put back the backup that the update made.

## Settings

Nothing here is required. Put settings in the file `.env`, and run
`docker compose up -d` again. The installer keeps what you add.

| Setting | What it does | Usual value |
| --- | --- | --- |
| `PORCHSIDE_PORT` | Port on this computer (without a private network) | `8080` |
| `PORCHSIDE_BIND` | `127.0.0.1` if only this computer should reach it (without a private network) | `0.0.0.0` |
| `PORCHSIDE_URL` | Address people open. Set it if you use your own reverse proxy | |
| `PORCHSIDE_PROXY` | Address of that reverse proxy, so that password guessing is slowed down for each visitor and not for everyone | |
| `PORCHSIDE_CONVERSIONS` | Videos that may be converted at the same time | `2` |
| `PORCHSIDE_LOG` | How much is logged, such as `debug` | `info` |
| `PORCHSIDE_VERSION` | Stay at one version, such as `0.1.0` | The newest when you updated |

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
| `NETWORK_ALLOW` | `*` lets all computers on it reach each other | Only Porchside may |
| `NETWORK_DOMAIN` | Ending of device names on the network | `porch.internal` |
| `RELAY` | `false` turns off your own relay | `true` |
| `RELAY_LIST` | Extra relays. Leave it empty to only use your own | Tailscale's |
| `CADDY_TLS` | Caddy's `tls` line, such as `tls you@example.com` | |
| `HEADSCALE_VERSION`, `TAILSCALE_VERSION`, `CADDY_VERSION` | Versions to run | |

For anything else, add your own `compose.override.yaml` and list both files in
`COMPOSE_FILE`.

## Good to know

**About safety**

- Porchside makes its own SSH key when it first starts. A device's password is
  used once, to add that key, and isn't saved. Removing a device takes the key
  off it again, if the device is on. If the key may have been seen by someone,
  replace it on all devices at once under Settings.
- It remembers each device's identity, and refuses to connect if it changes.
- Someone with terminal access to a device can do anything its SSH user can. So
  can someone who may change files in that user's home folder, because the
  settings that decide who may sign in are in there. Limit people to a folder
  further down, such as `Documents`, or to looking only.
- Someone who may use a device's screen can do anything that the account they
  sign in with can.
- With a private network, everyone on the internet can open the sign-in page. It
  slows down guessing, but choose a password you use nowhere else.
- Computers on the private network can't reach each other, only Porchside can
  reach them. `NETWORK_ALLOW=*` changes that.
- Without a private network, Porchside uses plain http, so others on the same
  network could read along, passwords included. Only do that on a network where
  you trust everyone. On a server with a public address, set
  `PORCHSIDE_BIND=127.0.0.1` and put a reverse proxy with https in front of it
  before you start it.
- Browsers send the sign-in cookie of a plain http address to every port of that
  computer. So don't run apps you don't trust next to Porchside without https.

**About movies**

- Videos that a browser can't play are converted while you watch, which needs a
  reasonably fast computer. On iPhones that needs iOS 17.1 or newer.
- Subtitles inside a video can be shown if they are text. The ones on Blu-rays
  and DVDs are pictures, which isn't supported yet.

## Contributing

We are not accepting contributions yet, while the foundations are still changing.

## Licence

Porchside is licensed under the [GNU AGPL v3.0](LICENSE). The licences of what it
is built with are in the image, in `/usr/share/doc`. The pictures above show
scenes from [Sintel](https://durian.blender.org) and
[Big Buck Bunny](https://peach.blender.org), © Blender Foundation,
[CC BY 3.0](https://creativecommons.org/licenses/by/3.0/).

Porchside is an independent project and is not affiliated with Headscale or Tailscale.
