#!/bin/sh
# Set the system clock from a web server's Date header (no NTP on this device).
while true; do
  D=$(curl -sI -m 10 http://one.one.one.one | sed -n 's/^[Dd]ate: //p' | tr -d '\r')
  [ -n "$D" ] && date -u -D "%a, %d %b %Y %H:%M:%S GMT" -s "$D" > /dev/null
  [ -n "$D" ] && sleep 3600 || sleep 30
done
