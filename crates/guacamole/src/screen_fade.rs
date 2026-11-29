//! A cutscene's screen fade (openspec AS.1251): `Cutscene Camera - FX -
//! Fade Out/In` (`CS_Fading.ai`) spawns one `Generic_GraySquare` sprite at
//! the viewport's size, priority 1000, and slides its colour to the colour
//! asked over the time asked, keeping it as `fade sprite` in a fade
//! management record of `cs control data`'s `current cs` (its `extra
//! data`). The interface model holds the sprite and its colour; the TV
//! draws none of the model's sprites but [`crate::interface_host::DRAWN_SPRITES`],
//! and the grey square is the template of nine other scripts' sprites too
//! (the movies' faders, the pause, the interiors' darkness mask, the card
//! game), so the fade is found through the record, not the template.
//! Every built cutscene fades to black and back at its cuts; Flynn's
//! departure for 205 also whites the screen at alpha 100 and 200 at its two
//! bolts, each fade 0.01 s, under one step.

use guac_interface::sprite::{State, props};
use guac_script::Vm;

use crate::scripts::ScriptWorld;

/// The global the cutscene sequencer keeps its state in.
pub const CONTROL: &str = "cs control data";

/// The colour (four codes, red first) of the strongest showing cutscene
/// fade now, by its alpha; none while no fade sprite shows or its alpha is
/// 0.
pub fn screen_fade(vm: &Vm, world: &ScriptWorld) -> Option<[u8; 4]> {
    let keeper = world.interface()?;
    let model = keeper.model();
    let control = vm.global_peek(vm.program().global_named(CONTROL)?)?;
    let cs = vm.field(control, "current cs").map(|v| vm.value(v))?;
    let extra = vm.field(cs, "extra data").map(|v| vm.value(v))?;
    vm.set(extra)?
        .iter()
        .map(|&f| vm.value(f))
        .filter_map(|f| vm.field(f, "fade sprite"))
        .filter_map(|s| model.sprite_of(vm.value(s)))
        .map(|s| model.sprite(s))
        .filter(|s| s.state != State::Removed && s.properties & props::VISIBLE != 0)
        .map(|s| s.color)
        .filter(|c| c[3] > 0)
        .max_by_key(|c| c[3])
}

/// The colour every intro the TV holds for its hero opens on: black, cut
/// at once (each listed intro's first scene step fades to black over no
/// time, the census of openspec AS.1251).
pub const INTRO_OPENS: [u8; 4] = [0, 0, 0, 255];

/// The steps past its release a held intro has to put up its first fade
/// before the opening's cover lifts anyway (each listed intro's does within
/// 5, headless).
pub const OPENING_CAP: u32 = 60;

/// A level's intro from its hold to its first fade (openspec AS.1300): the
/// original's level definition lets its intro go at the level's start (its
/// STARTUP's last op) and the intro's first scene step cuts to black, so no
/// frame of the bare level shows before it. The TV holds the intro until
/// the hero's entry beam lands (stand-in ledger `spawn`) and its scene
/// starts a few steps after that, so the opening's black is drawn from the
/// hold until the scripts' own first fade (or [`OPENING_CAP`] steps past
/// the release).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct IntroOpening {
    opening: bool,
    since: u32,
}

impl IntroOpening {
    /// One script step: whether the intro is still held, and the fade read.
    pub fn step(&mut self, held: bool, fade: Option<[u8; 4]>) {
        if held {
            *self = Self {
                opening: true,
                since: 0,
            };
        } else if self.opening {
            self.since += 1;
            if fade.is_some() || self.since > OPENING_CAP {
                self.opening = false;
            }
        }
    }

    /// Whether the opening's black stands.
    pub fn covers(&self) -> bool {
        self.opening
    }
}

/// What covers the screen (openspec AS.1300): the scripts' fade, else the
/// intro's opening black while [`IntroOpening::covers`] and a hero is in
/// or on his way (one whose scripts are off never lets the intro go, so the
/// level shows).
pub fn cover(fade: Option<[u8; 4]>, opening: bool, hero_live: bool) -> Option<[u8; 4]> {
    fade.or((opening && hero_live).then_some(INTRO_OPENS))
}

/// What covers the screen while the TV holds a level for a level change
/// (openspec AS.1301): the fade the last frame drew stays up until the next
/// level's run takes over. A scene that fades out to change level (Flynn's
/// departure for 205 to black over 0.5 s) is taken down with its run, its
/// cleanup clearing the fade on the change's own step; the original's load
/// screen comes up behind that black, where the TV would show the bare
/// level again while it starts reading the next.
pub fn through_change(
    shown: Option<[u8; 4]>,
    drawn: Option<[u8; 4]>,
    changing: bool,
) -> Option<[u8; 4]> {
    shown.or(drawn.filter(|_| changing))
}

/// What a drawn frame shows of the fades the steps since the last one
/// left: the strongest, so a fade that lives one step shows on the frame
/// after it even when two steps fall between frames (openspec AS.1251: the
/// departure's flashes are each one 60 Hz step), else the last step's.
pub fn shown(last: Option<[u8; 4]>, strongest: Option<[u8; 4]>) -> Option<[u8; 4]> {
    match (last, strongest) {
        (Some(l), Some(s)) if s[3] > l[3] => Some(s),
        (None, s) => s,
        (l, _) => l,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// openspec AS.1301: a level change holds the last drawn fade once the
    /// scripts' is gone, and only a level change.
    #[test]
    fn a_level_change_holds_the_last_fade_drawn() {
        let black = Some(INTRO_OPENS);
        assert_eq!(through_change(None, black, true), black);
        assert_eq!(through_change(None, black, false), None, "no change");
        assert_eq!(through_change(None, None, true), None, "nothing drawn");
        let white = Some([255, 255, 255, 100]);
        assert_eq!(
            through_change(white, black, true),
            white,
            "the scripts' own"
        );
    }

    /// openspec AS.1300: the intro's opening black covers the level while
    /// the opening stands and its hero is live, and nothing else.
    #[test]
    fn a_held_intro_covers_the_level_while_its_hero_is_live() {
        assert_eq!(cover(None, true, true), Some(INTRO_OPENS));
        assert_eq!(cover(None, true, false), None, "a join that fell back");
        assert_eq!(cover(None, false, true), None, "no intro held");
        let white = Some([255, 255, 255, 100]);
        assert_eq!(cover(white, true, true), white, "the scripts' own fade");
        assert_eq!(cover(white, false, false), white);
    }

    /// openspec AS.1300: the opening stands from the hold through the
    /// release until the scripts' first fade, or the cap.
    #[test]
    fn an_intros_opening_lasts_from_its_hold_to_its_first_fade() {
        let mut o = IntroOpening::default();
        o.step(false, None);
        assert!(!o.covers(), "no intro held");
        o.step(true, None);
        assert!(o.covers());
        for _ in 0..4 {
            o.step(false, None);
            assert!(o.covers(), "released, its scene not up yet");
        }
        o.step(false, Some(INTRO_OPENS));
        assert!(!o.covers(), "the scripts' black takes over");
        o.step(true, None);
        for _ in 0..OPENING_CAP {
            o.step(false, None);
        }
        assert!(o.covers());
        o.step(false, None);
        assert!(!o.covers(), "past the cap");
    }

    /// openspec AS.1251: a flash that lived one step between two frames
    /// still shows on the next; a steady fade shows its last step.
    #[test]
    fn a_frame_shows_the_strongest_fade_since_the_last() {
        let white = |a| Some([255, 255, 255, a]);
        assert_eq!(
            shown(None, white(100)),
            white(100),
            "gone again by the frame"
        );
        assert_eq!(shown(white(40), white(200)), white(200));
        assert_eq!(shown(white(200), white(200)), white(200));
        assert_eq!(shown(None, None), None);
        let black = Some([0, 0, 0, 120]);
        assert_eq!(
            shown(black, Some([0, 0, 0, 90])),
            black,
            "the last where it's stronger"
        );
    }
}
