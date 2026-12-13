//! The hats' streams (openspec AS.2104): a hat box's hat, linked with the
//! level and joined to its run when the box asks for it, so the box's clone
//! of it draws at the reveal.
//!
//! - **What the original does.** A box asks for its hat by its own
//!   placement id (`Portal - Load Hat`: the outfit folder and three digits,
//!   loaded through `Game - Load Streaming Level` as an outfit stream). The
//!   archive's one running placement registers its hat template as the
//!   level's outfit record (`Portal - Register Outfit Item`) and takes itself
//!   off; once the stream state reads it in, the box clones that template
//!   at itself (scale 50, alpha 0, gravity off) and its eject behaviour
//!   raises, turns and fades it in over the open box.
//! - **What the TV does the same.** The level's load links the script entry
//!   of every hat the level's boxes give ([`boxes_hats`]), from the
//!   extract's hats part (`guac_extract::hats`), after the card game's
//!   streams, through the same stream join ([`crate::card_game`]: its
//!   request taken at the step's end, its running placement joined from the
//!   next step, a hat asked again started again), so the register runs on
//!   the hat's own actor and the box clones a real template. Its models are
//!   the hats part's, read as the clone first draws.
//! - **What it leaves.** An extract the hats part hasn't reached links no
//!   hat, and the box clones nothing, as before (its `my hat` stays nothing).

use crate::scripts::Files;

/// The box's script, by its file name.
pub const HAT_BOX: &str = "Hat_Pickup.ai";

/// A placement's activity state as a template: one never runs.
const TEMPLATE: u32 = 5;

/// Every hat's archive, `outfit/hat_NNN.bld` ([`guac_extract::hats`]), as
/// the stream join keys its archives.
pub fn archives() -> &'static [&'static str] {
    static ALL: std::sync::OnceLock<Vec<&'static str>> = std::sync::OnceLock::new();
    ALL.get_or_init(|| {
        guac_extract::hats::archives()
            .into_iter()
            .map(|a| &*Box::leak(a.into_boxed_str()))
            .collect()
    })
}

/// Whether `archive` is one of the hats'.
pub fn is_hat(archive: &str) -> bool {
    archives().contains(&archive)
}

/// The hat a stream request's `text` asks for, by archive ([`box_hat`]'s
/// in its place where it's set).
pub fn asked(text: &str) -> Option<&'static str> {
    guac_extract::hats::asked(text).map(|n| archives()[box_hat().unwrap_or(n)])
}

/// Whether a figure's saved hat word (the scripts' `pp_Hat`: the hat's
/// number and one, 0 bare) names a hat of the disc (openspec AS.2106): 0
/// and a word past the disc's hats (a later game's, a hand-edited row) name
/// none, so the TV puts neither in his tag.
pub fn wearable(word: u32) -> bool {
    word != 0 && usize::try_from(word - 1).is_ok_and(|n| n < guac_extract::hats::COUNT)
}

/// `GUAC_TEST_BOX_HAT` (a `test-hooks` build alone): every box gives hat
/// `N`, linked and joined in its own's place, so a TV run shows any hat of
/// the disc through a box's reveal (openspec AS.2104's sheet). The box's
/// own id still marks what it collects. Unset, unreadable or off the disc,
/// nothing changes.
pub fn box_hat() -> Option<usize> {
    #[cfg(feature = "test-hooks")]
    {
        std::env::var("GUAC_TEST_BOX_HAT")
            .ok()
            .and_then(|v| v.trim().parse::<usize>().ok())
            .filter(|&n| n < guac_extract::hats::COUNT)
    }
    #[cfg(not(feature = "test-hooks"))]
    {
        None
    }
}

/// The hats the boxes placed in the file linked as `unit` give, each once,
/// in the boxes' order: a box gives the hat its own placement id numbers. A
/// box placed as a template gives none; one asleep does (it wakes as a hero
/// comes near).
pub fn boxes_hats(files: &Files, unit: u16) -> Vec<&'static str> {
    let mut out: Vec<&'static str> = Vec::new();
    for p in files.placed.iter().filter(|p| {
        p.obj.unit == unit
            && p.activity_state != TEMPLATE
            && p.script
                .as_deref()
                .and_then(|s| s.rsplit(['/', '\\']).next())
                .is_some_and(|f| f.eq_ignore_ascii_case(HAT_BOX))
    }) {
        let Ok(n) = usize::try_from(p.id) else {
            continue;
        };
        if let Some(&hat) = archives().get(n)
            && !out.contains(&hat)
        {
            out.push(hat);
        }
    }
    out
}

/// [`boxes_hats`] over a level's own file, read alone: the load decides by
/// it which hats to link before it links anything.
pub fn file_boxes_hats(igz: &guac_formats::igz::Igz<'_>) -> Result<Vec<&'static str>, String> {
    let files = Files::read(&[(0, igz)])?;
    let hats = boxes_hats(&files, 0);
    Ok(match box_hat() {
        Some(n) if !hats.is_empty() => vec![archives()[n]],
        _ => hats,
    })
}

/// Every hat a level links (openspec AS.2105): the ones its boxes give
/// first ([`file_boxes_hats`]), then every other hat of the disc, so a
/// figure who wears one (his saved hat, put on at his join,
/// `treasure::wear_at_join`) has its stream to join on any level, his own
/// box's or not. A hat is one small script entry; its model is read only
/// when a clone of it first draws.
pub fn file_hats(igz: &guac_formats::igz::Igz<'_>) -> Result<Vec<&'static str>, String> {
    let mut hats = file_boxes_hats(igz)?;
    for &a in archives() {
        if !hats.contains(&a) {
            hats.push(a);
        }
    }
    Ok(hats)
}

#[cfg(test)]
mod tests {
    use guac_script::Obj;

    use super::*;
    use crate::scripts::Placed;

    const BOX: &str = "C:/tfb/Content/Levels/Includes/Hats/scripts/Hat_Pickup.ai";

    fn placed(unit: u16, index: u32, script: &str, state: u32, id: i32) -> Placed {
        let mut p = Placed::named(Obj { unit, index }, "a box", Some(script), state);
        p.id = id;
        p
    }

    /// Each box running or asleep gives the hat its id numbers, once each,
    /// in their order; a template, a box of another file, an id off the
    /// disc's and another script give none.
    #[test]
    fn a_levels_boxes_give_the_hats_their_ids_number() {
        let files = Files {
            placed: vec![
                placed(3, 1, BOX, 4, 65),
                placed(3, 2, BOX, 2, 83),
                placed(3, 3, BOX, TEMPLATE, 0),
                placed(3, 4, BOX, 4, 65),
                placed(3, 5, BOX, 4, 96),
                placed(3, 6, BOX, 4, -1),
                placed(4, 7, BOX, 4, 54),
                placed(3, 8, "C:/l/Not_Hat_Pickup.ai", 4, 12),
                placed(3, 9, "c:\\l\\HAT_PICKUP.AI", 4, 54),
            ],
            ..Files::default()
        };
        assert_eq!(
            boxes_hats(&files, 3),
            [
                "outfit/hat_065.bld",
                "outfit/hat_083.bld",
                "outfit/hat_054.bld"
            ]
        );
        assert!(boxes_hats(&Files::default(), 3).is_empty());
    }

    /// A box's request names its hat as the stream join keys it.
    #[test]
    fn a_boxs_request_names_its_hats_archive() {
        assert_eq!(asked("outfit/Hat_065"), Some("outfit/hat_065.bld"));
        assert!(is_hat("outfit/hat_065.bld"));
        assert!(!is_hat("misc/cardgame_card_065.bld"));
        assert_eq!(asked("misc/cardgame_card_005"), None);
    }

    /// The stream join takes a box's ask for its hat, as it does a card
    /// stream's, and counts the hats among the streams whose records sit in
    /// parts of their own.
    #[test]
    fn the_stream_join_takes_a_hats_ask() {
        assert_eq!(
            crate::card_game::asked_all("outfit/Hat_065"),
            ["outfit/hat_065.bld"]
        );
        assert!(crate::card_game::asked_all("outfit/Hat_096").is_empty());
        assert!(crate::card_game::owns("scripts/hat_065.igz"));
        let mut s = crate::card_game::CardStreams::linked(&["outfit/hat_065.bld"], &[9]);
        assert!(s.take_request(Some("outfit/Hat_065")));
        assert!(!s.take_request(Some("outfit/Hat_064")), "a hat not linked");
    }
}
