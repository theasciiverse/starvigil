# Starvigil

Our own first-person space fight (job 18 of `ASSIGNMENTS-2026-11-16.md`,
job 4 of `ASSIGNMENTS-2026-12-06-backlog.md`), in the line of the 1979
cockpit starfield games. Rust + Ratatui, MIT, repo theasciiverse/starvigil
(private until David runs go-public). Built on rover 2026-12-06.

## Name

**Starvigil** (id `starvigil`), chosen by Claude 2026-12-06 as a working
name; David has the last word. You keep vigil over the starbases. Checked
2026-12-06: no crate, no GitHub repo of that name. Not checked: Steam,
itch.io, trademark registers. Dropped: Farwatch (several GitHub projects),
Starwarden (a Bevy shooter on GitHub), Starpicket (an Australian fence
post). Never use the original game's name, its enemies' name, or any Atari
name, here or in store text.

## The game

- `galaxy.rs`: a 12x7 chart, 3 to 4 starbases (Halden, Ostra, Kerrow,
  Amsel), 6 to 15 Shoal fleets of 1 to 4 ships. Every `move_every` seconds
  each fleet steps toward its nearest starbase (one in four sits out a
  move). A fleet on a base besieges it; after `siege_time` the base falls
  and the fleet gains a Darter. The fleet in your sector is frozen while
  you are there, and you being at a base holds its siege.
- `world.rs`: one sector in 3D. You (energy 9999, hull 3, seven systems
  Ok/Damaged/Destroyed), the Shoal (Darter 1 hp, Pike 3, Gulper 6; modes
  Close/Attack/Break, weaving), lances (homing a little when locked),
  sparks (can be shot down), particles, a wrapping starfield, the
  starbase. Fixed step `DT` = 1/60.
- `game.rs`: phases Title/Play/Over, views Front/Rear/Chart/Scan,
  hyperspace (cost 100 + 75 per sector, 2.5 s + 0.35 s per sector),
  docking (sector clear, within 32, speed 1 or less, 3 s), radio staleness,
  score and ranks, settings and best scores in the state folder.
- `pilot.rs`: the demo pilot (`--demo`), flying through the same commands
  as a player. Also used by the whole-mission test.
- `render.rs`: Braille starfield, shots and far ships; near ships and the
  starbase through `raster.rs` (En Prise's half-block rasteriser, with
  `blit_covered` added) laid over the Braille only where they cover; the
  chart, the scan, the panel and the tracking scope; title, help, over.
- `models.rs`: the meshes. `audio.rs`: synthesised sound (tspace's).
  `input.rs`: keys and gamepad (tspace's hold rule).

Damage effects: engines cap the speed (5, then 2), shields leak 35% when
damaged, lances fire from one side, a damaged computer cannot lock, the
scanner shows mirrored ghosts, the radio refreshes the chart every 30 s
(frozen when wrecked), the hyperdrive drifts a sector half the time (only
one-sector hops when wrecked).

## State

Settings (`settings.txt`), best scores (`best.txt`) and `session.log` in
`$XDG_STATE_HOME/starvigil`. `state_dir()` returns None under `cfg(test)`;
`Audio::new` is always silent in tests.

## Status

- 0.1.0 (2026-12-06): the whole game playable, solo, four levels, demo
  pilot, preview, catalog entry. Tuned only by the demo pilot (a perfect
  aim wins every level; it takes hits from Veteran up). Not yet played by
  a person.

## Next

- David's play-through, then tune: Shoal aim and fire rate per level,
  lance lock and homing, energy costs, fleet speed and siege time.
- Ideas: the Shoal hunting the player across the chart, a fleet attacking
  a starbase in view, a manual hyperspace (steer to stay on course) at
  Ace, more ship kinds, a second weapon.
- Two players (pilot and gunner) or LAN co-op were not attempted.

## Release

`.github/workflows/release.yml` (asciiroth's pattern, Rust pinned to
1.93.1, macos-15 and macos-15-intel). Linux builds are glibc (ALSA and
udev), built on Ubuntu 22.04. Tag `vX.Y.Z` matching Cargo.toml. The
preview is recorded by `asciiverse/record-preview.sh` (hub's castrec,
`--demo --seed`, 12 frames a second).
