#!/usr/bin/env bash
# Adds an account with the password in DEVICE_PASSWORD to a machine at GitHub,
# and lets it use SSH. Prints its home folder.
#
#     add-account.sh <name>
set -euo pipefail

if [ "$(uname)" = Darwin ]; then
  home=/Users/$1
  sudo sysadminctl -addUser "$1" -password "$DEVICE_PASSWORD" 2>&1 | grep -v -i password >&2 || true
  sudo mkdir -p "$home"
  sudo dseditgroup -o edit -a "$1" -t user com.apple.access_ssh || true
  sudo launchctl enable system/com.openssh.sshd
  sudo launchctl bootstrap system /System/Library/LaunchDaemons/ssh.plist >&2 || true
else
  home=/home/$1
  sudo useradd -m -s /bin/bash "$1"
  echo "$1:$DEVICE_PASSWORD" | sudo chpasswd
  echo "PasswordAuthentication yes" | sudo tee /etc/ssh/sshd_config.d/01-test.conf > /dev/null
  sudo systemctl restart ssh
fi
sudo chown "$1" "$home"
echo "$home"
