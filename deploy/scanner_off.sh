#!/bin/sh
# Put the Code CR8222 barcode scanner in Trigger Mode, so its red illumination and blue
# targeting lights stay off unless something triggers a scan. The factory setting on these
# units is Motion Detection mode (MD=1), which keeps the red light on.
# CDOPPMD0 changes the mode without saving it. Run CDOPSMD0 once by hand to save it to the scanner.
# WARNING: never use `NxExe prox2 barcode` to turn the scanner off. It powers off the whole device.
T=/dev/ttyUSB0
for i in $(seq 1 30); do [ -e $T ] && break; sleep 1; done
[ -e $T ] || exit 0
sleep 3   # scanner firmware needs up to 3 s after power-on
stty -F $T 115200 raw -echo
printf '\026CDOPPMD0\r' > $T
