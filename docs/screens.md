# Using a device's screen

Porchside shows the screen of a Mac, a PC or a Linux computer, and passes on
your mouse, keyboard and clipboard. It uses the screen sharing that the device
already has, and reaches it through SSH. So nothing has to be opened in a
firewall, and other computers on the network don't need to reach it.

## Turn it on

| Device | How |
| --- | --- |
| Mac | System Settings, General, Sharing, then turn on **Screen Sharing** |
| Windows Pro | Settings, System, **Remote Desktop** |
| Windows Home | Doesn't have Remote Desktop. Install a VNC server such as TightVNC, and let it accept connections from the PC itself |
| Linux with GNOME | Settings, System, **Remote Desktop** |
| Linux with KDE Plasma 6.7 or newer | **Remote Desktop** in System Settings |
| Any other Linux, also with an older KDE | `xrdp`, or a VNC server on port 5900 such as x11vnc, wayvnc or TigerVNC |

Then open the device in Porchside and choose **Screen**. You sign in with the
name and password that you use on the device itself. Porchside passes them on and
doesn't keep them.

GitHub's computers test this with macOS Screen Sharing, Windows Remote Desktop,
GNOME, KDE Plasma, xrdp and TigerVNC. The other servers in the table speak the
same languages, but haven't been tried yet.

## Who can use it

You, and the people you allow it for. On a device's page, choose what each person
may use: files, terminal and screen are separate. A screen gives at least as much
power over a device as its terminal, because whatever is open on it can be used
too.

## If something doesn't work

**"It doesn't pass its screen on"**: the device's SSH server refuses to connect
to anything. In its `sshd_config`, set `AllowTcpForwarding local` and restart the
SSH server.

**The clipboard doesn't work with a Mac**: macOS keeps the clipboard to itself
when someone other than the person at the Mac asks for it. Use the same account
for the screen as the one that Porchside signs in with. People you share the Mac
with also need to be allowed to use its terminal, because that is the way the
clipboard takes.

**Some letters are missing or wrong with GNOME, KDE or xrdp**: GNOME and KDE only
take letters that are on the keyboard you have chosen in their settings, and older
versions of xrdp only those of a US keyboard. Choose the same keyboard there as the
one you type on, or copy the letters and paste them.

**It ends right away with KDE**: before Plasma 6.7, KDE's Remote Desktop only sent
its picture as H.264 video, which Porchside can't show. Use a VNC server instead.

**A black screen with Windows**: only one person can use a PC at a time. Whoever
is sitting at it sees the sign-in page while you use it.
