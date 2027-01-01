//! Who is who: when a round starts, everyone has their name under their spider
//! for a moment. Under it, because there's the floor, and nothing to hide.

use crate::controls::{MOST_PLAYERS, Seats};
use crate::lettering::{Motif, Painted};
use crate::shown::Shown;
use crate::{Clock, Options, Session};
use bevy::prelude::*;
use sim::Phase;

/// How long the names stay after the signal to start, in seconds. The first time,
/// people still have to find out who they are.
const FIRST_ROUND: f32 = 2.5;
const LATER: f32 = 0.4;
/// They fade in the last part of that.
const FADE: f32 = 0.4;

/// How far under the middle of a spider, in meters.
const BELOW: f32 = 1.25;

/// How high its letters are, in a window of 1280 to 720.
const HIGH: f32 = 18.0;

/// A player's name.
#[derive(Component)]
pub struct Tag(usize);

/// Everything about it that changes.
type TagParts = (
    &'static Tag,
    &'static mut Painted,
    &'static mut ImageNode,
    &'static mut Node,
    &'static mut Visibility,
);

pub fn set_up(mut commands: Commands) {
    for player in 0..MOST_PLAYERS {
        let node = Node { position_type: PositionType::Absolute, ..default() };
        // The node begins in the middle of the text, whatever its width.
        let centered = UiTransform::from_translation(Val2::percent(-50.0, 0.0));
        // With a rim, so that it's readable on every wall.
        let painted = Painted::new(Motif::Rimmed(String::new()), 0.0, HIGH);
        commands.spawn((Tag(player), painted, node, centered, Visibility::Hidden));
    }
}

pub fn show(
    session: Res<Session>,
    seats: Res<Seats>,
    options: Res<Options>,
    clock: Res<Clock>,
    mut fight_for: Local<f32>,
    mut tags: Query<TagParts>,
) {
    let shown = session.shown();
    let view = shown.view();
    let waits = matches!(view.phase, Phase::GetReady { .. });
    *fight_for = if waits { 0.0 } else { *fight_for + clock.seconds * shown.speed() };
    let stays = if view.round == 1 { FIRST_ROUND } else { LATER };
    let strength = ((stays - *fight_for) / FADE).clamp(0.0, 1.0);

    // Not for a fight between bots, or in the pictures of a script.
    let is_paused = session.menu.is_paused();
    let people_play = match shown {
        Shown::Here(game) => !game.by_script && (is_paused || !session.menu.is_open()),
        Shown::Online(..) => true,
        Shown::Replay(_) | Shown::Again(..) => false,
    };
    let shows = people_play && !options.demo && strength > 0.0;
    let (lens, looks) = (&session.stage.lens, shown.looks());
    for (Tag(player), mut painted, mut shown_as, mut node, mut visibility) in &mut tags {
        let spider = view.players.get(*player).and_then(|it| view.spiders.get(it.spider?));
        let Some(spider) = spider.filter(|spider| shows && !spider.limp) else {
            visibility.set_if_neq(Visibility::Hidden);
            continue;
        };
        visibility.set_if_neq(Visibility::Inherited);
        let words = name(shown, &seats, *player);
        painted.set_if_neq(Painted::new(Motif::Rimmed(words), 0.0, HIGH));
        shown_as.color = looks.ink(*player).with_alpha(strength);
        let at = Vec2::from(spider.at.to_array()) - Vec2::Y * BELOW;
        let place = (at - lens.center - lens.shaken().0) / lens.size() * 100.0;
        node.left = percent(place.x + 50.0);
        node.top = percent((50.0 - place.y).min(96.0 - lens.free * 100.0));
    }
}

fn name(shown: Shown, seats: &Seats, player: usize) -> String {
    match shown {
        Shown::Online(online, session) => {
            let here = session.my_players();
            let is_me = here.contains(&player) && online.plan.players == 1;
            if is_me { "You".into() } else { shown.name(player) }
        }
        // Several people here, or nobody yet.
        _ if player < seats.devices.len() => seats.name(player),
        Shown::Here(game) if game.has_bot(player) => "bot".into(),
        _ => "free".into(),
    }
}
