#!/usr/bin/env bash
# Shares the screen of a Mac at GitHub, and lets the account that is signed in
# on it use SSH. That account gets the password in DEVICE_PASSWORD.
set -euo pipefail

# A new password would need the old one, which nobody knows. So it gets the same
# as an account that is made for this.
sudo sysadminctl -addUser porchtest -password "$DEVICE_PASSWORD" 2>&1 | grep -v "$DEVICE_PASSWORD" || true
accounts=/var/db/dslocal/nodes/Default/users
password=$(sudo plutil -extract ShadowHashData.0 raw "$accounts/porchtest.plist")
echo "::add-mask::$password"
sudo plutil -replace ShadowHashData -json '[]' "$accounts/$USER.plist"
sudo plutil -insert ShadowHashData.0 -data "$password" "$accounts/$USER.plist"
sudo plutil -replace authentication_authority -json '[";ShadowHash;HASHLIST:<SALTED-SHA512-PBKDF2,SRP-RFC5054-4096-SHA512-PBKDF2>"]' "$accounts/$USER.plist"
sudo killall opendirectoryd
sleep 5
dscl . -authonly "$USER" "$DEVICE_PASSWORD" && echo "The new password works"

sudo dseditgroup -o edit -a "$USER" -t user com.apple.access_ssh || true
# SSH doesn't trust keys in a folder that others could change.
ls -lde "$HOME" "$HOME/.ssh" || true
mkdir -p "$HOME/.ssh" && sudo chown "$USER" "$HOME" "$HOME/.ssh"
chmod go-w "$HOME" && chmod 700 "$HOME/.ssh"
sudo launchctl enable system/com.openssh.sshd
sudo launchctl bootstrap system /System/Library/LaunchDaemons/ssh.plist || true

# Nobody is there to say yes to these two in System Settings.
for right in kTCCServicePostEvent kTCCServiceScreenCapture; do
  sudo sqlite3 "/Library/Application Support/com.apple.TCC/TCC.db" "INSERT OR REPLACE INTO access
    (service, client, client_type, auth_value, auth_reason, auth_version, indirect_object_identifier, flags)
    VALUES ('$right', 'com.apple.screensharing.agent', 0, 2, 3, 1, 'UNUSED', 0)" || true
done
sudo /System/Library/CoreServices/RemoteManagement/ARDAgent.app/Contents/Resources/kickstart \
  -activate -configure -allowAccessFor -allUsers -privs -all -restart -agent
# Nobody is there to keep it awake either.
nohup caffeinate -dimsu > /dev/null 2>&1 &
open -a Terminal
sleep 5
nc -z 127.0.0.1 5900 && echo "Screen sharing is on"
