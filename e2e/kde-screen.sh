#!/usr/bin/env bash
# Runs KDE's desktop for the test account in a container, because the KDE that
# comes with GitHub's machines is too old, and shares its screen.
set -euo pipefail

user=$PORCHSIDE_TEST_USER
run=(docker exec -u "$user" -w "/home/$user" -e "HOME=/home/$user" -e "USER=$user" -e XDG_RUNTIME_DIR=/tmp/run)
# KDE only shares a screen that a graphics card draws, so there is a pretended one.
sudo modprobe vgem || { sudo apt-get install -qy "linux-modules-extra-$(uname -r)" && sudo modprobe vgem; }
docker run -d --name kde --network host --ipc host --cap-add SYS_NICE --device /dev/dri -v "/home/$user:/home/$user" fedora:45 sleep infinity
docker exec kde dnf -qy install --setopt=install_weak_deps=False krdp kwin xterm xclip openssl \
  xorg-x11-server-Xwayland pipewire wireplumber dbus-daemon dejavu-sans-mono-fonts mesa-dri-drivers mesa-libEGL libglvnd-gles
docker exec kde rpm -q krdp kwin
docker exec kde chmod -R a+rwX /dev/dri
docker exec kde useradd -M -u "$(id -u "$user")" "$user"
"${run[@]}" kde mkdir -m 700 /tmp/run
# shellcheck disable=SC2016
"${run[@]}" -d -e "PASSWORD=$PORCHSIDE_TEST_PASSWORD" -e KWIN_WAYLAND_NO_PERMISSION_CHECKS=1 \
  -e XDG_CURRENT_DESKTOP=KDE -e XDG_SESSION_TYPE=wayland kde dbus-run-session bash -c '
  exec > /tmp/run/log 2>&1
  pipewire & sleep 1; wireplumber &
  kwin_wayland --virtual --width 1280 --height 800 --xwayland --no-lockscreen --socket wayland-9 &
  until [ -S /tmp/run/wayland-9 ]; do sleep 0.5; done
  sleep 4
  export WAYLAND_DISPLAY=wayland-9 DISPLAY=:0
  xterm -maximized -fa Monospace -fs 14 &
  openssl req -x509 -newkey rsa:2048 -nodes -days 30 -subj /CN=porchtest -keyout /tmp/run/key -out /tmp/run/certificate 2> /dev/null
  export QT_FORCE_STDERR_LOGGING=1 QT_LOGGING_RULES="*krdp*=true"
  krdpserver --plasma -u "$USER" -p "$PASSWORD" --certificate /tmp/run/certificate --certificate-key /tmp/run/key &
  wait'
for _ in $(seq 40); do nc -z 127.0.0.1 3389 && break; sleep 1; done
nc -z 127.0.0.1 3389 && echo "KDE shares its screen"
