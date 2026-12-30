# Dryline

Original real-time strategy game. Rust, Bevy 0.20 (wgpu), desktop and browser (WebGPU).

## Originality rule
Everything in this repo is our own: names, factions, machines, silhouettes, colours,
maps, text, sound. Only genre mechanics are shared with other RTS games. Do not
borrow names, designs, creatures or story from existing games, films or books.

## World
Karst is a desert planet with a permanent storm front, the Dryline. Its lightning
fuses sand into **fulgurite**: branching, glowing teal glass. Glass is the only
currency worth fighting for. A storm wrecks what it catches in the open and
leaves fresh deposits behind, so the front is both the threat and the harvest.

## The map
96 × 96 tiles, made from a number and point-symmetric, so neither side has an advantage.
The two bases sit on plateaus in opposite corners. Four smaller plateaus beside glass
fields have room for a second base.

## The storm
The first one comes in the third minute, and each is wider and harsher than the last
until the third. It gathers at the edge for 20 seconds, harmlessly, then crosses the map
in a straight line. One storm never passes over both bases, and they take turns.
- On sand it slows machines and wears them down. On bedrock they are safe.
- Sight is halved inside it, on bedrock too. Machines go on driving and fighting.
- Lightning strikes at buildings, and a Vane draws the strikes near it to itself.
- Gleaners look for bedrock on their own. A direct order overrides that.

## Factions
| Faction | Idea | Colours |
|---|---|---|
| Meridian Survey | cartographers, precise, long range | ivory + cobalt |
| Cinder Combine | furnace guild, slow and heavy | charcoal + vermilion |
| Windward Compact | storm chasers, fast, fragile | sage + violet |

## Units
- **Gleaner**: harvester. Wide six-wheeled body, front comb that lifts glass, glowing hopper.
- **Jackal**: scout. Four big open wheels on long arms, twin light guns.
- **Mastiff**: main tank. Four separate track pods, low wedge hull, single cannon.
- **Heron**: artillery. Two-legged walker that kneels to fire a long rail.

## Structures (only on bedrock)
Each stands within three tiles of another one of ours. Only an Anchor may stand apart, on
any bedrock in sight, and starts a second base there.
- **Anchor**: headquarters driven into the rock, central mast.
- **Vane**: power, twice as much inside a storm. Vertical-axis wind rotor with a lightning rod.
- **Kiln**: refinery. Round furnace, glowing glass channel, dock for Gleaners.
- **Foundry**: vehicle factory with a sliding roof.
- **Spire**: radar, enables the minimap while powered. A storm close by jams it; a second
  Spire clear of the weather keeps the map.
- **Lance**: defensive turret, needs power.
- **Crucible**: late and expensive, one per side. A launch silo: over five minutes
  of full power it readies the missile that carries a Small Sun.

## The Small Sun
Our superweapon: a missile with a captured spark of the Dryline in its nose.
It climbs out of its Crucible on a column of smoke, leaves the sky, and ten
seconds after the launch comes down nose first on a spot that everybody can see.
Fireball, shock wave, then a mushroom cloud that stands over the crater. Bedrock is
no shelter, friend and foe burn alike, and a storm blows it off course. The crater
glows, cools, and leaves the richest glass on the map.
It can be switched off on the start screen.

This weapon is drawn as realistically as we can: real fire, smoke and light, not
stylised ones. `dryline_view::missile` is its one flight path for every crate.

## Balance
Prices and strengths are in `crates/sim/src/stats.rs`, and `tests/balance.rs` plays the fights that
have to come out right:
- For equal money Mastiffs beat Jackals, a pack of Jackals beats Herons, and Herons beat
  Mastiffs from afar. One Heron beats one of either. A mix beats tanks alone.
- Two Lances hold against about twice their price, but not for ever.

The difficulty levels differ only in how well the computer thinks; it pays, builds and sees
by the same rules as people do.

## Controls
The arrows, the screen edge, the minimap and the middle mouse button move the camera, Q and
E turn it. Orders have letters of their own, such as A for attack-move and S for stop. No key
may do both. The whole list is on the pause screen: `controls` in `crates/hud/src/strings.rs`.
A gamepad works too. All text is in Russian and English.

## Look
Low sun, long shadows, amber sand against teal glass. Wind ripples, glittering
grains, drifting dust, volumetric storm wall lit from inside by lightning.

## Playing online
Two players, no server of ours. The host's game makes an invitation code, the guest's
a reply; both travel through any chat, and the two machines then talk directly over
WebRTC. Public STUN servers only tell each machine its own address.

Both sides run the whole match and exchange nothing but orders, given a few ticks
ahead. That works only while both worlds stay identical, so:
- `crates/sim` uses no library maths beyond `+ - * /` and `sqrt`: see `exact.rs`.
- Nothing changes the world outside `World::step`.
- `World::digest` is compared every second.
- Players with other rules cannot meet: `rules()` in `crates/view/src/online.rs` makes a number
  out of the stats and a short match, and both must have the same.

There is no pause. A player who is out of sight or offline is waited for.

`dryline --host DIR --autoplay` and `dryline --join DIR --autoplay` play a match by
themselves: see `crates/game/src/rehearsal.rs`.

## Building for the browser
`node tools/build_web.mjs` puts the page into `dist`, `node tools/serve.mjs` shows it on
this computer. The page finds its files wherever it lies, also in a subfolder. It starts
in Russian, with `?lang=en` in English.

A browser has one thread for the whole game, so the build is made for speed, not for size.
It loads the light set of models and starts at medium quality; a PC has the detailed set.

A browser also compiles each new material only when it is first drawn, and the picture
stands still for up to a second meanwhile. So whatever a match needs is drawn once behind
the menu, if only as a speck: see `ghost` in `crates/hud/src/overlay.rs`.

## Coordinates
1 tile = 1.0 world unit. Sim `(x, y)` maps to Bevy `(x, elevation, y)`.
Facing is radians, 0 along +x, growing towards +y.

## Crates and ownership
| Crate | Contents |
|---|---|
| `crates/sim` | rules, pathfinding, combat, economy, fog, storm, AI. No engine types |
| `crates/net` | direct connection between two players, turns in step |
| `crates/view` | bridge: `Sim`, `Orders`, `Selection`, `SimEvent`, fixed tick, the online match |
| `crates/world` | terrain, sand and glass shaders, sky, light, fog of war, storm visuals |
| `crates/models` | procedural meshes, materials and animation for units and structures |
| `crates/fx` | muzzle flashes, tracers, explosions, dust, lightning, synthesised audio |
| `crates/hud` | camera, selection, orders, sidebar, minimap, gamepad, lobby |
| `crates/game` | glue: app setup, sim tick, state flow, web page |

`crates/sim/src/api.rs` is the shared contract. Change it only by agreement.
