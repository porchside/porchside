#!/bin/sh
set -e
echo "maya:$DEVICE_PASSWORD" | chpasswd
if [ -e /dev/net/tun ]; then
  mkdir -p /var/run/tailscale
  tailscaled --state=mem: > /tmp/tailscaled.log 2>&1 &
fi

# A screen that only this computer itself can reach.
printf '%s' "$DEVICE_PASSWORD" | vncpasswd -f > /home/maya/.screen
chown maya /home/maya/.screen
su maya -c 'Xvnc :0 -localhost -rfbport 5900 -geometry 1280x800 -SecurityTypes VncAuth -PasswordFile ~/.screen' > /tmp/screen.log 2>&1 &
su maya -c 'cd; export DISPLAY=:0; until xterm -fa "DejaVu Sans Mono" -fs 15 -bg "#17323a" -fg "#eef4f1" -geometry 90x24+60+50; do sleep 1; done' > /dev/null 2>&1 &
# Alpine's SSH server doesn't pass anything on unless it is told to.
exec /usr/sbin/sshd -D -e -o AllowTcpForwarding=local
