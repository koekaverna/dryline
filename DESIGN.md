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
- **Anchor**: headquarters driven into the rock, central mast.
- **Vane**: power. Vertical-axis wind rotor with a lightning rod.
- **Kiln**: refinery. Round furnace, glowing glass channel, dock for Gleaners.
- **Foundry**: vehicle factory with a sliding roof.
- **Spire**: radar, enables the minimap while powered.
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

## Look
Low sun, long shadows, amber sand against teal glass. Wind ripples, glittering
grains, drifting dust, volumetric storm wall lit from inside by lightning.

## Coordinates
1 tile = 1.0 world unit. Sim `(x, y)` maps to Bevy `(x, elevation, y)`.
Facing is radians, 0 along +x, growing towards +y.

## Crates and ownership
| Crate | Contents |
|---|---|
| `crates/sim` | rules, pathfinding, combat, economy, fog, storm, AI. No engine types |
| `crates/view` | bridge: `Sim`, `Orders`, `Selection`, `SimEvent`, fixed tick |
| `crates/world` | terrain, sand and glass shaders, sky, light, fog of war, storm visuals |
| `crates/models` | procedural meshes, materials and animation for units and structures |
| `crates/fx` | muzzle flashes, tracers, explosions, dust, lightning, synthesised audio |
| `crates/hud` | camera, selection, orders, sidebar, minimap, gamepad |
| `crates/game` | glue: app setup, sim tick, state flow, web page |

`crates/sim/src/api.rs` is the shared contract. Change it only by agreement.
