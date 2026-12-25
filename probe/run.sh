#!/bin/bash
# usage: run.sh <app>. Starts the runner user's own systemd and session bus,
# a headless gnome-shell in Ubuntu's mode, and probes one app in it.
set -u
APP=$1; HERE=$(cd "$(dirname "$0")" && pwd); export OUT=${OUT:-$PWD/out}; mkdir -p "$OUT"
export DEBIAN_FRONTEND=noninteractive
sudo apt-get update -qq
PKG="gnome-shell pipewire wireplumber python3-pil ubuntu-session gnome-shell-extension-ubuntu-dock yaru-theme-gnome-shell gnome-text-editor at-spi2-core dbus-user-session python3-gi gir1.2-atspi-2.0 gir1.2-gtk-4.0 gir1.2-gtk-3.0 python3-gi-cairo python3-xlib xwayland tesseract-ocr imagemagick x11-utils xdotool fonts-ubuntu fonts-dejavu"
[ $APP = portal ] && PKG="$PKG xdg-desktop-portal xdg-desktop-portal-gnome gstreamer1.0-pipewire gstreamer1.0-tools gstreamer1.0-plugins-base gstreamer1.0-plugins-good"
case $APP in gedit) PKG="$PKG gedit" ;; writer) PKG="$PKG libreoffice-writer libreoffice-gtk3" ;; ptyxis) PKG="$PKG ptyxis" ;; gterm) PKG="$PKG gnome-terminal" ;; pdf-evince) PKG="$PKG evince" ;; pdf-papers) PKG="$PKG papers" ;; esac
sudo apt-get install -y -qq $PKG >"$OUT/apt.log" 2>&1 || tail -20 "$OUT/apt.log"
if [ "$APP" = code ]; then
  curl -fsSL -o "$RUNNER_TEMP/code.deb" "https://update.code.visualstudio.com/latest/linux-deb-x64/stable" && sudo apt-get install -y -qq "$RUNNER_TEMP/code.deb" >>"$OUT/apt.log" 2>&1
fi
[ "$APP" = firefox-snap ] && sudo snap install firefox
{ lsb_release -ds; gnome-shell --version; dpkg-query -W gnome-shell mutter-common libgtk-4-1 at-spi2-core xwayland gnome-text-editor code google-chrome-stable 2>/dev/null; google-chrome --version; firefox --version; ls /usr/share/xsessions /usr/share/wayland-sessions; dpkg -S /usr/share/xsessions/* /usr/share/wayland-sessions/* ; } >"$OUT/versions.txt" 2>&1
cat "$OUT/versions.txt"
sudo loginctl enable-linger "$USER"; sleep 3
export XDG_RUNTIME_DIR=/run/user/$(id -u) DBUS_SESSION_BUS_ADDRESS=unix:path=/run/user/$(id -u)/bus
sudo chown "$USER" "$XDG_RUNTIME_DIR"
export XDG_CURRENT_DESKTOP=ubuntu:GNOME XDG_SESSION_TYPE=wayland XDG_SESSION_DESKTOP=ubuntu GNOME_SHELL_SESSION_MODE=ubuntu DESKTOP_SESSION=ubuntu WAYLAND_DISPLAY=wayland-9 LANG=C.UTF-8
unset NO_AT_BRIDGE CHROME_HEADLESS GNOME_ACCESSIBILITY ACCESSIBILITY_ENABLED QT_ACCESSIBILITY DISPLAY
systemctl --user import-environment XDG_CURRENT_DESKTOP XDG_SESSION_TYPE XDG_SESSION_DESKTOP GNOME_SHELL_SESSION_MODE DESKTOP_SESSION WAYLAND_DISPLAY LANG
dbus-update-activation-environment --systemd --all >/dev/null 2>&1
mkdir -p ~/.local/share/gnome-shell/extensions
cp -r "$HERE/audie-tools@probe" ~/.local/share/gnome-shell/extensions/
[ $APP = noext ] && gsettings set org.gnome.shell enabled-extensions "[]" || gsettings set org.gnome.shell enabled-extensions "['audie-tools@probe']"
# headless there is no gnome-session: stand in for the targets it would reach
U=~/.config/systemd/user; mkdir -p $U
for t in gnome-session-x11-services-ready gnome-session-x11-services; do printf '[Unit]\nDescription=probe\n' >$U/$t.target; done
printf '[Unit]\nBindsTo=graphical-session.target\nAfter=graphical-session-pre.target\n' >$U/probe-session.target
systemctl --user daemon-reload; systemctl --user start probe-session.target; systemctl --user is-active graphical-session.target
systemctl --user start pipewire.socket pipewire wireplumber
gsettings set org.gnome.shell welcome-dialog-last-shown-version 99
echo "default toolkit-accessibility: $(gsettings get org.gnome.desktop.interface toolkit-accessibility); experimental-features default: $(gsettings get org.gnome.mutter experimental-features)"
[ $APP = portal ] || systemctl --user mask xdg-desktop-portal.service xdg-desktop-portal-gnome.service xdg-desktop-portal-gtk.service 2>/dev/null
shell_start() { systemd-run --user --quiet --collect --unit=probe-shell -p StandardOutput=append:$OUT/shell.log -p StandardError=append:$OUT/shell.log -E XDG_SESSION_TYPE=wayland gnome-shell --mode=ubuntu --headless --virtual-monitor 1600x1000 $MON2 --wayland-display wayland-9; }
MON2=""; case $APP in *-2mon) MON2="--virtual-monitor 1280x800"; APP=${APP%-2mon} ;; esac
shell_start
[ $APP = noext ] && sleep 12
for i in $(seq $([ $APP = noext ] && echo 1 || echo 40)); do gdbus call --session -d ai.fazer.ProbeTools -o /ai/fazer/ProbeTools -m ai.fazer.ProbeTools.Eval 'return 1' >/dev/null 2>&1 && break; sleep 1; done
echo "shell up after $i s"
case $APP in native) S=native.py ;; noext) S=noext.py ;; portal) S=portal.py ;; *) S=shelltree.py ;; esac
timeout 600 /usr/bin/python3 "$HERE/$S" "$APP" 2>&1 | tee "$OUT/result.txt"
grep -v "^$" "$OUT/shell.log" | grep -i "probe\|JS ERROR\|Xwayland\|X11 display" | head -30
journalctl --user --no-pager -n 400 >"$OUT/journal.log" 2>&1
exit 0
