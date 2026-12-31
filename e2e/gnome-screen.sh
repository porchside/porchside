#!/usr/bin/env bash
# Runs GNOME for the test account on a Linux machine at GitHub that has no
# screen, and shares it like Settings, System, Remote Desktop does.
set -euo pipefail

sudo apt-get install -qy --no-install-recommends gnome-shell gnome-remote-desktop gnome-settings-daemon \
  pipewire pipewire-pulse wireplumber xwayland dbus-user-session adwaita-icon-theme fonts-dejavu-core \
  libglib2.0-bin x11-xserver-utils xterm xclip

user=$PORCHSIDE_TEST_USER
# These machines tell every account to use the folders of their own one.
sudo sed -i '/^XDG_\(RUNTIME_DIR\|CONFIG_HOME\)=/d' /etc/environment
sudo loginctl enable-linger "$user"
id=$(id -u "$user")
for _ in $(seq 20); do sudo test -S "/run/user/$id/bus" && break; sleep 1; done
as() {
  sudo -u "$user" env -C "/home/$user" HOME="/home/$user" XDG_RUNTIME_DIR="/run/user/$id" \
    DBUS_SESSION_BUS_ADDRESS="unix:path=/run/user/$id/bus" XDG_SESSION_TYPE=wayland XDG_CURRENT_DESKTOP=GNOME "$@"
}
as systemctl --user start pipewire wireplumber

as mkdir -p .local/share/gnome-remote-desktop
as openssl req -x509 -newkey rsa:2048 -nodes -days 30 -subj /CN=porchtest \
  -keyout .local/share/gnome-remote-desktop/key.pem -out .local/share/gnome-remote-desktop/cert.pem 2> /dev/null
folder=/home/$user/.local/share/gnome-remote-desktop
as grdctl --headless rdp set-tls-key "$folder/key.pem"
as grdctl --headless rdp set-tls-cert "$folder/cert.pem"
as grdctl --headless rdp set-credentials "$user" "$PORCHSIDE_TEST_PASSWORD" > /dev/null
as grdctl --headless rdp disable-view-only
as grdctl --headless rdp enable
# The mouse begins in a corner, and leaving it would open the overview.
as gsettings set org.gnome.desktop.interface enable-hot-corners false

as systemd-run --user --unit=shell -E XDG_SESSION_TYPE=wayland -E XDG_CURRENT_DESKTOP=GNOME \
  gnome-shell --headless --wayland
for _ in $(seq 30); do
  key=$(sudo find "/run/user/$id" -maxdepth 1 -name '.mutter-Xwaylandauth.*')
  [ -n "$key" ] && break
  sleep 1
done
# There is no screen until someone connects, and then GNOME shows its overview.
# shellcheck disable=SC2016
as systemd-run --user --unit=terminal -E DISPLAY=:0 -E "XAUTHORITY=$key" bash -c '
  until xrandr | grep -q " connected.*1280x800"; do sleep 0.5; done
  sleep 3
  xterm -maximized -fa Monospace -fs 14 &
  sleep 3
  gdbus call --session --dest org.gnome.Shell --object-path /org/gnome/Shell \
    --method org.freedesktop.DBus.Properties.Set org.gnome.Shell OverviewActive "<false>"
  wait'
for _ in $(seq 20); do nc -z 127.0.0.1 3389 && break; sleep 1; done
nc -z 127.0.0.1 3389 && echo "GNOME shares its screen"
gnome-shell --version
grdctl --version || dpkg -s gnome-remote-desktop | grep Version
