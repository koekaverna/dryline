# Dryline

A real-time strategy game about a desert where storms fuse the sand into glass.
Gather the glass, build on the rock, and be somewhere else when the front comes back.

**[Play it in the browser](https://dryline.koe.rocks/?lang=en)**. It needs WebGPU and is tested in Chrome.

![The start screen with the three factions](docs/screens/menu.jpg)

| | |
|---|---|
| ![Tanks and artillery fighting over a glass field](docs/screens/battle.jpg) | ![The storm wall, lit from inside by lightning](docs/screens/storm.jpg) |
| A fight over a glass field | The storm front, lit from inside |
| ![A base on bedrock](docs/screens/base.jpg) | ![The explosion of a Small Sun](docs/screens/small-sun.jpg) |
| A base on bedrock | A Small Sun, the superweapon |

All pictures are from the PC version.

## The game
- **The storm is threat and harvest.** It wears down whatever it catches on the sand, blinds the
  radar and leaves fresh glass behind. Bedrock is shelter.
- **Three factions**: the Meridian Survey shoots further, the Cinder Combine is tougher but slower,
  the Windward Compact is faster but frailer.
- **Four machines, seven structures**, and room on the map for a second base.
- **The Small Sun**, a missile that takes a base with it. It can be switched off.
- **Against the computer** on three levels that all play by the same rules as you, **or against
  a friend** over the internet, PC or browser, without a server: one sends an invitation code,
  the other sends back a reply. Some strict networks do not let two computers meet like this.
- In English and Russian, with mouse and keyboard or a gamepad.

## Controls
| | |
|---|---|
| Left button, drag | select |
| Right button | move, attack, harvest |
| `A`, then left button | attack-move |
| `S` | stop |
| Arrows, screen edge | camera |
| Wheel, `Q` `E` | zoom, rotate |
| `Tab` | whole army |
| `L` | English or Russian |

The pause screen (`Esc`) has the whole list.

## Building
With a recent [Rust](https://rustup.rs):
```
git clone https://github.com/koekaverna/dryline.git
cd dryline
cargo run -p dryline
```
The first build takes a while. The PC version is tested on Windows only. It starts in Russian,
`L` switches to English.

The browser version also needs [Trunk](https://trunkrs.dev), Node.js and
`rustup target add wasm32-unknown-unknown`:
```
node tools/build_web.mjs
node tools/serve.mjs
```

## How it is made
Rust and [Bevy](https://bevy.org). The rules run apart from the picture and give the same match on
every machine, so two players exchange nothing but orders. Models, icons and sounds are made by
code in this repository; the font is Fira Sans (OFL). [DESIGN.md](DESIGN.md) describes the world, the rules and the crates.

## По-русски
**«Сухой фронт»** – стратегия в реальном времени о пустыне, где гроза плавит песок в стекло.
Собирайте стекло, стройтесь на скале и прячьте машины, когда фронт возвращается. Играть можно
против компьютера или с другом по сети.

**[Играть в браузере](https://dryline.koe.rocks/)**. Нужен браузер с WebGPU, проверено в Chrome.
