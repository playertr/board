#!/bin/sh
# Run on the PM3 as root after copying this folder and the `board` binary to /init/orca/.
# Makes the board start at boot from internal storage, without the USB stick.
set -e
cd /init/orca
[ -f board.env ] || cp board.env.example board.env
[ -f cards.txt ] || cp cards.txt.example cards.txt
chmod +x board
mount -o remount,rw /
cp orca-board.service orca-clock.service orca-scanner.service /etc/systemd/system/
[ -f orca-doom.service ] && cp orca-doom.service /etc/systemd/system/
systemctl daemon-reload
# The stock NxProx app (nx.service) starts at boot when no USB autorun is present and
# takes over the screen and NFC reader.
systemctl mask nx.service
systemctl disable init-abtproxy.service 2>/dev/null || true
systemctl enable orca-clock.service orca-scanner.service orca-board.service
mount -o remount,ro / || true   # enabling/masking writes to /etc, so the rootfs stays rw until here
echo "Installed. Edit /init/orca/board.env and cards.txt, then: systemctl reboot"
