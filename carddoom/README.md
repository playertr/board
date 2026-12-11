# carddoom

[Freedoom](https://freedoom.github.io/) on an INIT PROXmobil3, played with a transit card.
It uses the [doomgeneric](https://github.com/ozkl/doomgeneric) engine, and draws directly to `/dev/fb0`.

**Controls:** tap a card to fire. Fire also sends Enter and `y`, so menus work too.
Hold a card and a wheel along the bottom of the screen cycles
FIRE → FWD → LEFT → RIGHT → OPEN → BACK → MENU. Lift the card to do the highlighted action.
The game quits after `CARDDOOM_IDLE_S` seconds (default 180) without a card.

Settings (environment variables): `CARDDOOM_STEP_MS` (wheel step, default 700) and
`CARDDOOM_LIFT_LAG_MS` (reader removal latency to subtract, default 0).
`carddoom --probe` prints timestamped NFC reader events instead of starting the game.

## Build and install

```sh
git clone --depth 1 https://github.com/ozkl/doomgeneric   # or set DOOMGENERIC_DIR
cargo zigbuild --release --target armv7-unknown-linux-gnueabihf.2.28
```

Copy `target/armv7-unknown-linux-gnueabihf/release/carddoom` and `freedoom1.wad`
(from the [Freedoom releases](https://github.com/freedoom/freedoom/releases)) to `/init/orca/doom/`.
Install `orca-doom.service` in `/etc/systemd/system/`. The service stops the departure board
while it runs and restarts the board when Doom exits.
See the parent README for the hold-to-launch trigger.

## License

GPL-2.0-only, because it links the GPL-2.0 doomgeneric engine. The rest of this repository is MIT.
