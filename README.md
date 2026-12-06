# Starvigil

**THE SHOAL IS COMING. YOU ARE ALL THAT STANDS BETWEEN IT AND THE STARBASES.**

Starvigil is a first-person space fight in the terminal. You sit in the
cockpit of a lone picket ship with the stars streaming past. Out across
the galactic chart, the fleets of the Shoal are closing on your starbases,
Halden, Ostra, Kerrow and Amsel, one sector at a time. Pick a fleet on the
chart, punch into hyperspace, and fight it where you find it.

The Shoal flies three kinds of ship. **Darters** are quick little
arrowheads that weave as they come in. **Pikes** reach for you with two
long prongs and take three hits to break. **Gulpers** are swollen,
spined things that soak up six lances and spit sparks back as fast as you
can dodge them. Each one is modelled in 3D and drawn two pixels to a
character cell, over a starfield drawn in Braille.

Keep an eye on the chart while you fight. A fleet that sits on a starbase
long enough takes it, and a fleet that takes a base grows. Everything you
do costs energy: the engines, the shields, every lance and above all every
jump. Sparks that the shields stop still shake things loose, and your
seven systems (engines, shields, lances, tracking computer, sector scanner,
subspace radio and hyperdrive) break one by one: a damaged radio leaves
the chart out of date, a damaged scanner shows ghosts, a damaged
hyperdrive drops you in the wrong sector. Without shields a spark goes
through the hull, and the hull takes three. Get home to a starbase, come
in slow, and it fills your tanks and fixes everything.

Clear every fleet and you win. Lose the last starbase, the ship, or all
your energy, and you do not. Either way the mission ends with a score and
a rank, from Hangar Sweeper to Star Marshal.

## Controls

| Key | |
|---|---|
| Arrows | steer (hold) |
| Space | fire lances (hold) |
| 0 to 9, + and - | engine setting |
| F, R | front view, rear view (lances fire out of the back in the rear view) |
| G | galactic chart; the arrows choose a sector |
| H or Enter | hyperspace to the chosen sector |
| L | sector scan, seen from above |
| Tab | next view |
| S | shields up or down |
| C | tracking computer on or off |
| T | next target |
| P, M, ? | pause, sound, every key |
| Esc | menu |

The tracking computer puts brackets on its target, points to it when it is
off the screen, and shows where it sits from your nose in the little scope
at the right of the panel. Line it up in range and the brackets turn red:
**locked**, and your lances bend onto it.

To dock, clear the starbase's sector, come within 30 at speed 1 or less,
and hold there for a moment.

A gamepad works too: the left stick or the d-pad steers, A fires (and
confirms), the bumpers change speed, the left trigger picks the next
target, X raises the shields, Y opens the chart, B jumps, Back changes the
view and Start opens the menu.

## Levels

- **Cadet**: six fleets and four starbases, and a Shoal that misses a lot
- **Line**: nine fleets and four starbases
- **Veteran**: twelve fleets, sharper aim, faster fleets
- **Ace**: fifteen fleets and only three starbases

## Running

```bash
starvigil              # the title screen
starvigil --play       # straight into a mission
starvigil --demo       # watch the demo pilot fly missions
starvigil --level ace  # cadet, line, veteran or ace (remembered)
starvigil --mute
```

It needs a terminal of at least 80x24 with UTF-8, truecolour and a font
with Braille; 100x30 or bigger is better. In a terminal with the kitty
keyboard protocol (kitty, WezTerm, foot, Ghostty and others) you can steer
and fire at the same time; elsewhere a terminal repeats only the last key
held, which a gamepad avoids.

Settings, best scores and the session log are kept in
`$XDG_STATE_HOME/starvigil` (usually `~/.local/state/starvigil`).
`STARVIGIL_LOG=debug` writes every key and a snapshot each second to the
log.

## Building

```bash
cargo build --release
```

Rust 1.93 or newer. On Linux, sound needs the ALSA headers
(`libasound2-dev`) and the gamepad needs `libudev-dev`;
`cargo build --no-default-features` leaves the gamepad out.

The rasteriser in `src/raster.rs` comes from Asciiverse's En Prise, which
had it from Ratty's Cube.

## Credits

Starvigil is an Asciiverse game, MIT licensed.
