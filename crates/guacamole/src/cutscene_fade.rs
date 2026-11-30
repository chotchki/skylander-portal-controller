//! A cutscene's screen fade over the level (openspec AS.1251,
//! [`guacamole::screen_fade`]): read after every script step, the
//! strongest since the last drawn frame kept, so a fade that lives one step
//! (Flynn's departure's white flashes at its bolts) shows on the next
//! frame; drawn as one full-screen colour over the level and its HUD, under
//! the interiors' darkness, the pause and the alerts, while the level has
//! started. The sprite's own art (a grey square) isn't drawn: its colour is.
//! While the level's intro waits for its hero's entry beam, the intro's
//! opening black covers the level (openspec AS.1300).

use bevy::prelude::*;
use guacamole::frame::Frame;
use guacamole::scripts::{ScriptRuntime, ScriptWorld};

use crate::play::{Play, PlaySystems};

/// Over the HUD and its numbers (800, 850) and the announcements (860),
/// under the interiors' darkness (870), the pause (900) and the alerts.
const FADE_Z: i32 = 865;

pub(crate) struct CutsceneFadePlugin;

impl Plugin for CutsceneFadePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Fade>()
            .add_systems(
                FixedUpdate,
                latch_fade
                    .after(Frame::Scripts)
                    .before(Frame::Actors)
                    .run_if(resource_exists::<ScriptRuntime>)
                    .run_if(resource_exists::<ScriptWorld>),
            )
            .add_systems(Update, draw_fade.after(PlaySystems));
    }
}

/// The last step's fade, the strongest since the last drawn frame, and the
/// colour the last frame drew (the test mirror's `fade`, a burst frame's
/// line).
#[derive(Resource, Debug, Clone, Copy, Default, PartialEq)]
pub(crate) struct Fade {
    pub last: Option<[u8; 4]>,
    pub strongest: Option<[u8; 4]>,
    pub drawn: Option<[u8; 4]>,
    /// The level's intro from its hold to its first fade (openspec AS.1300).
    pub opening: guacamole::screen_fade::IntroOpening,
}

#[derive(Component)]
struct FadeScreen;

fn latch_fade(runtime: Res<ScriptRuntime>, world: Res<ScriptWorld>, mut fade: ResMut<Fade>) {
    let now = guacamole::screen_fade::screen_fade(&runtime.vm, &world);
    fade.last = now;
    fade.opening.step(world.intro_waiting(), now);
    if let Some(c) = now
        && fade.strongest.is_none_or(|s| c[3] > s[3])
    {
        fade.strongest = Some(c);
    }
}

fn draw_fade(
    mut commands: Commands,
    (play, world, runs, choice): (
        Option<Res<Play>>,
        Option<Res<ScriptWorld>>,
        Query<&crate::hero_scripts::HeroRun>,
        Option<Res<crate::level_choice::LevelChoice>>,
    ),
    mut fade: ResMut<Fade>,
    mut screens: Query<(Entity, &mut BackgroundColor), With<FadeScreen>>,
) {
    let started = play.as_deref().is_some_and(Play::started);
    // openspec AS.1300: a held intro's opening black over the level until
    // its scripts' first fade ([`guacamole::screen_fade::cover`]).
    let hero_live = play
        .as_deref()
        .and_then(Play::hero)
        .and_then(|h| runs.get(h).ok())
        .is_some_and(|r| !matches!(r.join, crate::hero_scripts::Join::Off(_)));
    let scripted = guacamole::screen_fade::cover(
        guacamole::screen_fade::shown(fade.last, fade.strongest),
        fade.opening.covers() || world.as_deref().is_some_and(ScriptWorld::intro_waiting),
        hero_live,
    );
    // openspec AS.1301: the last fade drawn held while the level is held
    // for a change ([`guacamole::screen_fade::through_change`]).
    let changing = choice.as_deref().is_some_and(|c| c.changing());
    let shown =
        guacamole::screen_fade::through_change(scripted, fade.drawn, changing).filter(|_| started);
    fade.strongest = None;
    fade.drawn = shown;
    let Some([r, g, b, a]) = shown else {
        for (e, _) in &screens {
            commands.entity(e).despawn();
        }
        return;
    };
    let colour = Color::srgba_u8(r, g, b, a);
    if let Some((_, mut bg)) = screens.iter_mut().next() {
        if bg.0 != colour {
            bg.0 = colour;
        }
        return;
    }
    commands.spawn((
        FadeScreen,
        Node {
            position_type: PositionType::Absolute,
            left: px(0),
            top: px(0),
            width: percent(100),
            height: percent(100),
            ..default()
        },
        BackgroundColor(colour),
        GlobalZIndex(FADE_Z),
        Pickable::IGNORE,
    ));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn screens(app: &mut App) -> Vec<Color> {
        let mut q = app
            .world_mut()
            .query_filtered::<&BackgroundColor, With<FadeScreen>>();
        q.iter(app.world()).map(|b| b.0).collect()
    }

    /// openspec AS.1251: a fade a step left draws one screen of its colour
    /// on the next frame even when the step after cleared it, follows a
    /// steady fade, and goes once the fades are clear; nothing before the
    /// level has started.
    #[test]
    fn a_fade_draws_one_screen_of_its_colour_and_a_one_step_flash_shows() {
        let mut app = App::new();
        app.init_resource::<Fade>().add_systems(Update, draw_fade);
        app.insert_resource(Fade {
            last: None,
            strongest: Some([255, 255, 255, 100]),
            drawn: None,
            ..default()
        });
        app.update();
        assert!(screens(&mut app).is_empty(), "not before the level starts");
        app.insert_resource(Play::started_for_tests(Entity::PLACEHOLDER));
        app.insert_resource(Fade {
            last: None,
            strongest: Some([255, 255, 255, 100]),
            drawn: None,
            ..default()
        });
        app.update();
        assert_eq!(
            app.world().resource::<Fade>().drawn,
            Some([255, 255, 255, 100])
        );
        assert_eq!(
            screens(&mut app),
            vec![Color::srgba_u8(255, 255, 255, 100)],
            "the one-step flash"
        );
        app.update();
        assert!(screens(&mut app).is_empty(), "one frame of it");
        app.world_mut().resource_mut::<Fade>().last = Some([0, 0, 0, 200]);
        app.update();
        app.update();
        assert_eq!(screens(&mut app), vec![Color::srgba_u8(0, 0, 0, 200)]);
        app.world_mut().resource_mut::<Fade>().last = None;
        app.update();
        assert!(screens(&mut app).is_empty(), "clear");
    }
}
