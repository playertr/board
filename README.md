# board

A real-time transit departure board built with [Slint](https://slint.dev/), displaying arrivals from the [OneBusAway](https://onebusaway.org/) Puget Sound API. Uses the NFC reader and QR scanner to change which station/stop it displays!

https://github.com/user-attachments/assets/16e82ed4-b6b6-4870-b0fd-e419f2d7a738

On the PROXmobil3, you can tap NFC cards to the builtin reader or scan QR codes with the builtin scanner to change which stop is displayed.

Designed to run on a PROXmobil3 with a framebuffer display, but also works as a desktop window for development. 

Displays route icons for Link, Sounder, the Seattle Center Monorail, Metro RapidRide, and Swift BRT.

For communications with the builtin cvend plug on the proxmobil3, it uses my [feigctrl](https://github.com/benorei/feigctrl) library (not yet on crates.io).

This is a fork of the original project by [haylinmoore](https://github.com/haylinmoore/board). I added enhanced graphics, NFC, and QR support.

![The transit board showing departures for Westlake Station](readme-photos/example2.png)
![The transit board showing departures for the Hwy 99 & 196 St bus stop](readme-photos/example3.png)

## Configuration

Requires the `OBA_API_KEY` environment variable to be set with an [OneBusAway Puget Sound API key](https://www.soundtransit.org/help-contacts/business-information/open-transit-data-otd). Email `oba_api_key@soundtransit.org` to request one. Until then, you can use the key `TEST` which doesn't use real data but will still show something!

## Download

You can download precompiled binaries for Mac OS and the Proxmobil3 from the "releases" section on the right. The one just labeled `board` is for the PM3.

## Usage
Takes no command line arguments, but the `OBA_API_KEY` environment variable must be set.

```
board
```

Example:
```
OBA_API_KEY=your-key cargo run
```

## How to use / NFC & QR Codes
After startup, it will begin to communicate with the NFC reader (/dev/ttyUSB3) and read from the barcode scanner (/dev/ttyUSB0) on the proxmobil3 or the command line (stdin) on desktop. NFC card text records, QR codes or command line inputs should be formatted like:

```
Station Name:agency_station1 agency_station2 ...\n
```
The formatting is the same regardless of how it's being entered. 

**NFC Tags**
For an NFC tag, use an app like NFC21 Tools to write the string as text to a programmable NTAG213/215/216 tags (these are the most common tags you can get online). I've only tested it with NTAG215 tags, but it should work with all three.

**QR Codes**
The best way to make a QR code is the command line utility `qrencode` (`brew install qrencode` on mac). Don't use online QR code generators, as these often put their own links in the QR code that redirect to your content, which will not work on the pm3.

The newline at the end is required because the code uses the `getline` function.
The barcode scanner can be configured to automatically send a newline after every scan instead (this makes it easier to do other stuff with the reader too!)

**Building your own station string**
The station/stop codes must be prefixed with the agency number (40 for Sound Transit and 1 for King County Metro). If you're using an app like OneBusAway to get the stop number, prefix the agency number to what you see in the app. For example, the Broadway E & E Mercer St northbound stop is listed as `#11200` in the app, but you should enter `1_11200` in this program because the agency number for KCM is 1. Seattle-area agency numbers are available in [`/agencies.txt`](/agencies.txt).

Tapping an NFC tag or scanning a new qr code will let you change the station at any time!

## Example QR codes
<img src="qrs/udistrict-withbus.jpeg" width=200></img>
<img src="qrs/udistrict-nobus.jpeg" width=200></img>
<img src="qrs/evergreen-pt.jpeg" width=200></img>

More codes are available in [`/qrs`](/qrs).

## Example stop strings for NFC/QR
```
Judkins Park Station:40_E01-T1 40_E01-T2 1_35922 1_35911 1_35924 1_35923

King Street Station:40_S_KS 40_S_KS_T3

Chinatown/King Street:40_S_KS 40_S_KS_T3 40_621 40_623

Hwy 99 & 196th St:29_2764 29_3247 29_3246 29_3225 29_1503 29_1007

Westlake Station:40_1108 40_1121 96_WL 1_26680

Seattle Ferry Terminal:95_7 1_1889 20_1323

Bainbridge Island Terminal:95_3 20_861

Capitol Hill Station:1_11175 40_99610 40_99603
```
## Building

### Desktop (MacOS/Linux)

```
echo "U District:40_990001 40_990002" | OBA_API_KEY=your-key cargo run
```
It cannot be built for Windows due to dependence on UNIX system functions.

### ARM (PROXmobil3)

```
cargo zigbuild --release --target armv7-unknown-linux-gnueabihf.2.28 --no-default-features --features proxmobil3
```

## Deploying to PROXmobil3
1. Build the ARM binary (see above).

2. Copy the binary to the device's USB drive over SSH:
   ```
   scp -O target/armv7-unknown-linux-gnueabihf/release/board root@<DEVICE_IP>:/init/board/efad/mp_sd
   ```

   You can also just put it in the root directory of the connected USB drive for the same effect.

3. Make the file runnable (Only needs to be done the first time you copy it over)
   ```
   chmod +x /init/efad/mp_sd/board
   ```

4. Disable default UI (only persists until next reboot)
   ```
   sudo systemctl stop nx
   sudo systemctl stop init-abtproxy
   ```

5. Run!
   ```
   /init/efad/mp_sd/board
   ```

Because it was run over SSH, it will only run as long as the SSH session is active. To run it automatically when the pm3 starts up, put this in the `autorun.sh` script in the root directory of your USB drive:

```
systemctl stop nx  # stop default graphics
systemctl stop init-abtproxy  # stop default graphics
OBA_API_KEY=your_key /init/efad/mp_sd/board
```



## Debug CLI

Inspect raw API data and see how arrivals are deduplicated:

```
OBA_API_KEY=your-key cargo run --bin debug_arrivals -- "University District" 40_990001 40_990002
```
## License & Attribution

[MIT](LICENSE)

Scheduled trip icon from: https://www.svgrepo.com/svg/532122/clock-three

Ferry icon from: https://www.svgrepo.com/svg/15727/ferry

Washington State DOT logo from: https://commons.wikimedia.org/wiki/File:WSDOT_Logo.svg

Sound Transit route icons from: https://commons.wikimedia.org/wiki/File:Line_1_(Sound_Transit)_icon.svg

Swfit BRT route icons from: https://commons.wikimedia.org/wiki/Category:Swift_Bus_Rapid_Transit

RapidRide route icons from: https://commons.wikimedia.org/wiki/Category:RapidRide_icons

Seattle Streetcar icon from: https://commons.wikimedia.org/wiki/File:Seattle_Streetcar_symbol.svg

## Fork additions: tap any card (ORCA, credit card, blank tag)

This fork lets the board respond to cards that don't carry an NDEF stop record,
such as an ORCA (DESFire) card. Taps are matched against `cards.txt`
(default `/init/efad/mp_sd/cards.txt`, override with `BOARD_CARDS`), which is
re-read on every tap:

```
# <card UID hex, or * for any card>=Name on screen:stop_id stop_id ...
04AABBCCDDEEFF=Westlake:40_1108 40_1121 1_26680
*=Westlake:40_1108 40_1121 1_26680
```

The card UID is printed to `log_board.txt` (`card uid ...` / `card payload hex ...`) when you tap.
NTAG stickers with a text record still work as before.

Other changes:
- Idle screen shows "Tap your ORCA card"; it returns there and stops polling the API
  `BOARD_ACTIVE_MIN` minutes (default 10) after the last tap.
- OBA requests back off for up to ~10 s, which helps with the rate-limited `TEST` key.
- An empty NTAG no longer panics the NFC thread.
- On the PM3, launch with `systemd-run` (not `nohup`/`setsid` from an SSH session),
  because sshd runs per-connection units that kill leftover processes.
- `BOARD_QR=0` skips the QR/barcode scanner thread.

### Doom easter egg (optional)

Set `BOARD_DOOM_AFTER_S` (e.g. `3`) to enable it. Holding a card on the reader that long
starts an orange arc filling over the screen; once it closes (`BOARD_DOOM_FILL_S`, default `5`
seconds later) the board runs `systemctl --no-block start orca-doom.service`, which stops the
board and runs [`carddoom`](carddoom/README.md). Lifting the card early cancels. ORCA card
removal is detected from the reader's EMV status message (byte 11 = `0x15`).

`vendor/slint-backend-linuxfb` is a patched copy of the crates.io crate (MIT): it draws
single-buffered into the visible framebuffer page, because page flips via
`FBIOPUT_VSCREENINFO` flicker on the PM3's i.MX6. It is wired in with `[patch.crates-io]`.

## Deploying on a PM3 (survives reboots, no USB stick)

The files in [`deploy/`](deploy/) install the board on the PM3's internal storage:

1. Build: `cargo zigbuild --release --target armv7-unknown-linux-gnueabihf.2.28 --no-default-features --features proxmobil3`
2. Copy `target/armv7-unknown-linux-gnueabihf/release/board` and everything in `deploy/` to
   `/init/orca/` on the device (`/init` is writable ext4 and survives reboots).
3. On the device, run `sh /init/orca/install.sh`. Then edit `/init/orca/board.env` (API key, time zone)
   and `/init/orca/cards.txt`, and run `systemctl reboot`.

What `install.sh` sets up:
- **orca-board.service** runs the board from `/init/orca` with `board.env`, restarts it if it
  exits, and stops the stock software first.
- **The stock NxProx app (`nx.service`) is masked.** Without a USB stick it starts at boot
  and takes over the screen and NFC reader. `init-abtproxy.service` is disabled.
- **orca-clock.service** runs `clock_sync.sh`. The device has no NTP, so the script sets the clock from
  a web server's HTTP `Date` header every hour. Set the display time zone with `TZ=` in `board.env`.
- **orca-scanner.service** runs `scanner_off.sh` (see the scanner notes below).

To update the board later: copy the new binary to `/init/orca/board`, then `systemctl restart orca-board`.
Logs are in `/tmp/log_board.txt` and in `journalctl -u orca-board`.

### PM3 quirks

- **The root filesystem is read-only.** Run `mount -o remount,rw /` before editing `/etc`
  (units, `/root/.ssh/authorized_keys`), and `mount -o remount,ro /` afterwards.
- **SSH sessions kill their child processes.** sshd runs each connection as its own systemd unit,
  so anything started with `nohup`/`setsid`/`&` dies when you log out. Use a service or
  `systemd-run`. Reboot with `systemctl reboot`; a backgrounded `reboot` may be killed first.
- **Barcode scanner lights.** The scanner is a Code CR8222 on `/dev/ttyUSB0` (FTDI, 115200 8N1) that
  accepts text commands (an optional `\x16` prefix, ending in `\r`; it replies in XML). Out of the box it's in
  Motion Detection mode, so the red light stays on and a blue bar flashes now and then. Trigger Mode
  turns them off:
  ```sh
  stty -F /dev/ttyUSB0 115200 raw -echo
  printf '\026CDOPGMD\r' > /dev/ttyUSB0   # query the mode; the reply is <CD><OP MD="1" />
  printf '\026CDOPSMD0\r' > /dev/ttyUSB0  # Trigger Mode, saved to the scanner
  printf '\026CDOPSMD1\r' > /dev/ttyUSB0  # back to Motion Detection
  ```
  `orca-scanner.service` re-applies Trigger Mode (not saved) at every boot, in case the scanner gets reset.
  `BOARD_QR=0` only stops the board from reading the scanner. It doesn't turn the lights off.
- **Never run `NxExe prox2 barcode`.** It does turn the scanner off, but it also cuts power to
  the whole device (screen, network). Only unplugging and replugging it brings it back.
- **NFC reader (FEIG, `/dev/ttyS3`).** It needs a `Status` reply to every `Heartbeat`.
  ORCA/DESFire cards show up as `UnhandledCard`. Lifting one off shows up as an `EMVStatus`
  message with byte 11 = `0x15`, not as `DESFireCardRemoved`. NTAG stickers send
  `CardEnteredField`/`CardLeftField`.
- **Display.** `/dev/fb0` is 800x480 XRGB8888 with an 800x960 virtual size. See the
  flicker note under the Doom section.
- **BusyBox userland.** It has no `awk` or `ps -o`, and `od` and `timeout` take different options from the GNU versions.
- **OneBusAway `TEST` key.** It works but often returns 429 errors. Request a real key from
  `oba_api_key@soundtransit.org`.
