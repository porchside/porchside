#!/bin/sh
set -e
echo "maya:$DEVICE_PASSWORD" | chpasswd
if [ -e /dev/net/tun ]; then
  mkdir -p /var/run/tailscale
  tailscaled --state=mem: > /tmp/tailscaled.log 2>&1 &
fi
exec /usr/sbin/sshd -D -e
