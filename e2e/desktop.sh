#!/usr/bin/env bash
# The desktop of a made-up computer, for the pictures in the README. Its screen
# is shared with the password in ~/.screen.
set -euo pipefail
cd
chmod 600 .screen
export DISPLAY=:7 XDG_CURRENT_DESKTOP=XFCE LIBGL_ALWAYS_SOFTWARE=1
settings=.config/xfce4/xfconf/xfce-perchannel-xml
mkdir -p "$settings"
photo=$HOME/Photos/Summer/IMG_2041.jpg
cat > "$settings/xfce4-desktop.xml" <<XML
<?xml version="1.0" encoding="UTF-8"?>
<channel name="xfce4-desktop" version="1.0">
  <property name="backdrop" type="empty"><property name="screen0" type="empty"><property name="monitorVNC-0" type="empty"><property name="workspace0" type="empty">
    <property name="image-style" type="int" value="5"/>
    <property name="last-image" type="string" value="$photo"/>
  </property></property></property></property>
  <property name="desktop-icons" type="empty"><property name="style" type="int" value="0"/></property>
</channel>
XML
cat > "$settings/xsettings.xml" <<'XML'
<?xml version="1.0" encoding="UTF-8"?>
<channel name="xsettings" version="1.0">
  <property name="Net" type="empty">
    <property name="ThemeName" type="string" value="Greybird"/>
    <property name="IconThemeName" type="string" value="Adwaita"/>
  </property>
  <property name="Gtk" type="empty"><property name="FontName" type="string" value="Inter 11"/></property>
</channel>
XML
cat > "$settings/xfwm4.xml" <<'XML'
<?xml version="1.0" encoding="UTF-8"?>
<channel name="xfwm4" version="1.0">
  <property name="general" type="empty">
    <property name="theme" type="string" value="Greybird"/>
    <property name="title_font" type="string" value="Inter Bold 10"/>
  </property>
</channel>
XML
start() { setsid -f "$@" > /dev/null 2>&1 < /dev/null; }
setsid -f Xtigervnc :7 -localhost -rfbport 5900 -geometry 1440x900 -depth 24 -SecurityTypes VncAuth -PasswordFile .screen > .screen.log 2>&1 < /dev/null
sleep 3
start dbus-run-session -- bash -c 'xfwm4 & xfsettingsd & xfdesktop & xfce4-panel --disable-wm-check & sleep 6; mousepad "Documents/Garden plan.txt" & thunar Photos/Summer & wait'
sleep 12
