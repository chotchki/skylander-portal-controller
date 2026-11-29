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
