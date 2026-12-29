//! Matches over the network that play themselves, to see two copies of the game agree.
//!
//! `dryline --host DIR` and `dryline --join DIR` find each other by passing their codes
//! through files in DIR. `--orders` gives an order now and then and reports how the match
//! goes. `--autoplay` lets the computer play for both players besides; both sides need
//! it, also a browser, which has to be built with `--features capture`: `/#--autoplay`.

use bevy::prelude::*;
use dryline_sim::{Command, Kind, V2};
use dryline_view::online::{Online, Table};
use dryline_view::{MatchStarted, Orders, Sim};

/// Ticks between two reports, and between two orders.
const REPORT: u64 = 600;
const ORDER: u64 = 13;

pub fn plugin(app: &mut App, args: &[String]) {
    #[cfg(not(target_arch = "wasm32"))]
    for host in [true, false] {
        let name = if host { "--host" } else { "--join" };
        if let Some(folder) = args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)) {
            app.insert_resource(files::Meeting::new(host, folder)).add_systems(Update, files::meet);
        }
    }
    let asked = |name: &str| args.iter().any(|a| a == name);
    if asked("--autoplay") {
        app.add_systems(PreUpdate, hand_over);
    }
    if asked("--autoplay") || asked("--orders") {
        app.add_systems(Update, (order, report));
    }
}

/// Both sides have to do this before the first tick.
fn hand_over(mut started: MessageReader<MatchStarted>, mut sim: ResMut<Sim>) {
    if started.read().last().is_some() {
        info!("match started, we are {:?}", sim.local);
        sim.world.players.iter_mut().for_each(|p| p.is_ai = true);
    }
}

/// Sends a machine a few tiles away now and then, as a player would.
fn order(sim: Res<Sim>, mut orders: ResMut<Orders>, mut last: Local<u64>) {
    let world = &sim.world;
    if world.tick / ORDER == *last {
        return;
    }
    *last = world.tick / ORDER;
    let own: Vec<_> = world.entities.iter().filter(|e| e.owner == sim.local && matches!(e.kind, Kind::Unit(_))).collect();
    if let Some(unit) = own.get(*last as usize % own.len().max(1)) {
        let angle = *last as f32 * 2.4;
        let to = unit.pos + V2::new(angle.cos(), angle.sin()) * 4.0;
        orders.0.push(Command::AttackMove { units: vec![unit.id], to });
    }
}

fn report(sim: Res<Sim>, table: NonSend<Table>, mut last: Local<u64>, mut parted: Local<bool>) {
    let world = &sim.world;
    let Some(online) = &table.0 else { return };
    if world.tick / REPORT != *last {
        *last = world.tick / REPORT;
        let ping = online.ping().map_or(-1.0, |p| p * 1000.0);
        info!("rehearsal: minute {:.1}, {} things, ping {ping:.0} ms", world.tick as f32 / 1200.0, world.entities.len());
    }
    if let Some(parting) = online.parting().filter(|_| !*parted) {
        *parted = true;
        info!("rehearsal: parted at tick {}: {parting:?}", world.tick);
    }
}

#[cfg(not(target_arch = "wasm32"))]
mod files {
    use std::path::{Path, PathBuf};

    use dryline_view::Setup;

    use super::*;

    #[derive(Resource)]
    pub struct Meeting {
        host: bool,
        invitation: PathBuf,
        reply: PathBuf,
        written: bool,
        read: bool,
    }

    impl Meeting {
        pub fn new(host: bool, folder: &str) -> Self {
            let folder = Path::new(folder);
            Self { host, invitation: folder.join("invitation.txt"), reply: folder.join("reply.txt"), written: false, read: false }
        }
    }

    pub fn meet(mut meeting: ResMut<Meeting>, mut table: NonSendMut<Table>, setup: Res<Setup>) {
        let (ours, theirs) = if meeting.host { (&meeting.invitation, &meeting.reply) } else { (&meeting.reply, &meeting.invitation) };
        if table.0.is_none() && meeting.host && !meeting.written {
            table.0 = Some(Online::host(*setup));
        }
        let code = table.0.as_ref().and_then(Online::code).filter(|_| !meeting.written);
        let heard = std::fs::read_to_string(theirs).ok().filter(|_| !meeting.read);
        let written = code.is_some_and(|code| {
            // Under another name first, so that nobody reads half a code.
            let draft = ours.with_extension("part");
            std::fs::write(&draft, code).and_then(|()| std::fs::rename(&draft, ours)).is_ok()
        });
        let mut read = false;
        if let Some(code) = heard {
            read = match &mut table.0 {
                Some(online) if meeting.host => online.accept(&code).inspect_err(|e| error!("reply: {e:?}")).is_ok(),
                None if !meeting.host => {
                    table.0 = Online::join(&code, *setup).inspect_err(|e| error!("invitation: {e:?}")).ok();
                    true
                }
                _ => false,
            };
        }
        meeting.written |= written;
        meeting.read |= read;
    }
}
