#!/usr/bin/env bash
# The desktop of a made-up computer, for the pictures in the README. Its screen
# is shared with the password in ~/.config/screen.
set -euo pipefail
cd
chmod 600 .config/screen
export DISPLAY=:7 XDG_CURRENT_DESKTOP=XFCE LIBGL_ALWAYS_SOFTWARE=1
export XDG_CONFIG_HOME=$HOME/.config
settings=.config/xfce4/xfconf/xfce-perchannel-xml
mkdir -p "$settings"
photo=$HOME/Photos/Summer/IMG_2041.jpg
cat > "$settings/xfce4-panel.xml" <<'XML'
<?xml version="1.0" encoding="UTF-8"?>
<channel name="xfce4-panel" version="1.0">
  <property name="configver" type="int" value="2"/>
  <property name="panels" type="array">
    <value type="int" value="1"/>
    <property name="panel-1" type="empty">
      <property name="position" type="string" value="p=10;x=0;y=0"/>
      <property name="position-locked" type="bool" value="true"/>
      <property name="length" type="uint" value="100"/>
      <property name="size" type="uint" value="36"/>
      <property name="plugin-ids" type="array"><value type="int" value="1"/><value type="int" value="2"/><value type="int" value="3"/><value type="int" value="4"/></property>
    </property>
  </property>
  <property name="plugins" type="empty">
    <property name="plugin-1" type="string" value="applicationsmenu"/>
    <property name="plugin-2" type="string" value="tasklist"/>
    <property name="plugin-3" type="string" value="separator"><property name="expand" type="bool" value="true"/><property name="style" type="uint" value="0"/></property>
    <property name="plugin-4" type="string" value="clock"/>
  </property>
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
setsid -f Xtigervnc :7 -localhost -rfbport 5900 -geometry 1440x900 -depth 24 -SecurityTypes VncAuth -PasswordFile .config/screen > /dev/null 2>&1 < /dev/null
sleep 3
feh --no-fehbg --bg-fill "$photo"
start dbus-run-session -- bash -c 'xfwm4 & xfsettingsd & xfce4-panel --disable-wm-check & sleep 6; mousepad "Documents/Garden plan.txt" & thunar Photos/Summer & wait'
# The text is in front and in the middle, where the demo clicks before it writes.
window() { # window <name> <x,y,width,height>
  for _ in $(seq 40); do wmctrl -r "$1" -e "0,$2" && return; sleep 1; done
}
window "Summer" 60,50,680,470
window "Garden plan" 620,330,740,440
sleep 2
wmctrl -a "Garden plan"
sleep 3
