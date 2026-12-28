//! Who is who: when a round starts, everyone has their name under their spider
//! for a moment. Under it, because there's the floor, and nothing to hide.

use crate::controls::{MOST_PLAYERS, Seats};
use crate::menu::Screen;
use crate::shown::{Shown, name_and_color};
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

/// A player's name.
#[derive(Component)]
pub struct Tag(usize);

/// Everything about it that changes.
type TagParts = (
    &'static Tag,
    &'static mut Text,
    &'static mut TextColor,
    &'static mut TextShadow,
    &'static mut Node,
    &'static mut Visibility,
);

pub fn set_up(mut commands: Commands) {
    for player in 0..MOST_PLAYERS {
        let node = Node { position_type: PositionType::Absolute, ..default() };
        let look = (
            Text::default(),
            TextFont { font_size: FontSize::Px(19.0), ..default() },
            TextLayout::justify(Justify::Center).with_linebreak(LineBreak::NoWrap),
            // Readable on every wall.
            TextShadow { offset: Vec2::splat(1.5), color: Color::BLACK },
        );
        // The node begins in the middle of the text, whatever its width.
        let centered = UiTransform::from_translation(Val2::percent(-50.0, 0.0));
        commands.spawn((Tag(player), node, centered, look, TextColor::WHITE, Visibility::Hidden));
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
    let is_paused = *session.menu.screen() == Screen::Paused;
    let people_play = match shown {
        Shown::Here(game) => !game.by_script && (is_paused || !session.menu.is_open()),
        Shown::Online(..) => true,
        Shown::Replay(_) => false,
    };
    let shows = people_play && !options.demo && strength > 0.0;
    let lens = &session.stage.lens;
    for (Tag(player), mut text, mut ink, mut shadow, mut node, mut visibility) in &mut tags {
        let spider = view.players.get(*player).and_then(|it| view.spiders.get(it.spider?));
        let Some(spider) = spider.filter(|spider| shows && !spider.limp) else {
            visibility.set_if_neq(Visibility::Hidden);
            continue;
        };
        visibility.set_if_neq(Visibility::Inherited);
        text.set_if_neq(Text(name(shown, &seats, *player)));
        ink.0 = name_and_color(*player).1.with_alpha(strength);
        shadow.color = Color::BLACK.with_alpha(strength);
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
        _ => "free".into(),
    }
}
