//! The earlier report on the note prompt (openspec AS.1310): a capture
//! pressed near earlier reports puts the nearest on the prompt beside the
//! frame just taken, its own frame, note, date and build and the session's
//! sentence, paged through when several are near, and answered there.
//! [`crate::capture_note`] owns the prompt; this is its card.
//!
//! - CLEARED (the pad's top face, F1, a click) and STILL AN ISSUE (the left
//!   face, F2, a click) answer the report shown: a line of `reviews.jsonl`
//!   at once, then the next one asking. One made on this build asks
//!   nothing and takes no answer.
//! - The d-pad and the shoulders (and PageUp, PageDown) page, nearest
//!   first.
//! - Every report asking answered cleared and nothing typed: the prompt
//!   closes by itself ([`Card::done`]) and the fresh capture goes, as on
//!   Cancel. Any answered still keeps it up, the box still taking the
//!   keyboard and the last line saying so: Save keeps the capture with
//!   `follows` (an empty note too), Cancel drops it and keeps the answer.

use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex};

use bevy::prelude::*;
use bevy::text::{EditableText, LineBreak, TextCursorStyle};
use bevy::ui_widgets::{Button, TextInput};
use tracing::warn;

use crate::flag_near::{CardShot, NearItem, flag_mark, look_words, place_words};
use crate::flag_reports::{Look, Standing, Verdict};
use crate::input::FocusId;
use crate::pad::{Face, Labels, prompt};
use crate::theme::{Role, Step};
use crate::tv_state::Pen;

/// The prompt's panel with a card, design px: the fresh frame and the
/// card side by side inside the 1920 screen.
const PANEL_W: f32 = 1760.0;

/// The fresh capture's frame beside a card, design px (16:9).
const FRESH_W: f32 = 640.0;
const FRESH_H: f32 = 360.0;

/// The earlier report's frame on its card, design px (16:9).
pub(crate) const CARD_FRAME_W: f32 = 512.0;
pub(crate) const CARD_FRAME_H: f32 = 288.0;

/// The card's column, design px: its frame and two answers' worth of text
/// beside the fresh frame's 640.
const CARD_W: f32 = 960.0;

/// A note longer than this many characters is cut on the card, so the
/// prompt keeps to 1080 design px with a two-line claim under it (four
/// lines of body type at most; three ran 150 characters on the Mac).
const NOTE_SHOWN: usize = 160;

/// The card's header, frame slot, note, when-and-build line, the session's
/// line and the answer line: what a turn of the page writes again.
#[derive(Debug, Clone, Copy)]
pub(crate) struct CardEnts {
    header: Entity,
    frame: Entity,
    note: Entity,
    meta: Entity,
    claim: Entity,
    status: Entity,
    /// The panel's last line, saying how.
    hint: Entity,
}

/// A frame being read off its PNG, off the frame's thread.
type Landing = Arc<Mutex<Option<Result<Image, String>>>>;

/// The card: the reports near the press, the page shown and what was
/// answered in this prompt.
#[derive(Debug)]
pub(crate) struct Card {
    pub(crate) items: Vec<NearItem>,
    pub(crate) page: usize,
    /// Each answer given, latest last; one a report.
    pub(crate) answers: Vec<(String, Verdict)>,
    /// The reports asking an answer as the prompt opened.
    asking: Vec<String>,
    frames: HashMap<String, Handle<Image>>,
    landing: HashMap<String, Landing>,
    /// The folder whose frame is on the card's slot.
    on_slot: Option<String>,
    pub(crate) ents: Option<CardEnts>,
    /// An answer's button clicked, taken by the next `answer`.
    pub(crate) clicked: Option<Verdict>,
    /// The page's text needs drawing again.
    pub(crate) stale: bool,
    /// An answer was given this frame: the prompt may close by itself.
    pub(crate) answered_now: bool,
}

/// Whether a report takes an answer: any but this build's own.
fn answerable(item: &NearItem) -> bool {
    item.standing != Standing::Shows(Look::ReportedAlready)
}

impl Card {
    /// A card over `items`, none with none.
    pub(crate) fn new(items: Vec<NearItem>) -> Option<Self> {
        if items.is_empty() {
            return None;
        }
        let asking = items
            .iter()
            .filter(|i| matches!(i.standing, Standing::Shows(l) if l.asks()))
            .map(|i| i.report.folder.clone())
            .collect();
        Some(Self {
            items,
            page: 0,
            answers: Vec::new(),
            asking,
            frames: HashMap::new(),
            landing: HashMap::new(),
            on_slot: None,
            ents: None,
            clicked: None,
            stale: true,
            answered_now: false,
        })
    }

    pub(crate) fn shown(&self) -> &NearItem {
        &self.items[self.page]
    }

    pub(crate) fn answer_of(&self, folder: &str) -> Option<Verdict> {
        self.answers
            .iter()
            .rev()
            .find(|(f, _)| f == folder)
            .map(|a| a.1)
    }

    /// The page `by` on, round the ends.
    pub(crate) fn turn(&mut self, by: isize) {
        let n = self.items.len() as isize;
        self.page = (self.page as isize + by).rem_euclid(n) as usize;
        self.stale = true;
    }

    /// `verdict` for the report shown, kept and its folder handed back; none
    /// for one made on this build. The page then turns to the next report
    /// asking that has no answer yet, if any.
    pub(crate) fn give(&mut self, verdict: Verdict) -> Option<String> {
        let item = self.shown();
        if !answerable(item) {
            return None;
        }
        let folder = item.report.folder.clone();
        self.answers.retain(|(f, _)| *f != folder);
        self.answers.push((folder.clone(), verdict));
        let n = self.items.len();
        if let Some(next) = (1..n).map(|k| (self.page + k) % n).find(|&i| {
            let f = &self.items[i].report.folder;
            self.asking.contains(f) && self.answer_of(f).is_none()
        }) {
            self.page = next;
        }
        self.stale = true;
        Some(folder)
    }

    /// Every report that asked has an answer, and one at least asked.
    pub(crate) fn done(&self) -> bool {
        !self.asking.is_empty() && self.asking.iter().all(|f| self.answer_of(f).is_some())
    }

    /// The reports answered still: what a kept capture `follows`.
    pub(crate) fn stills(&self) -> Vec<String> {
        self.answers
            .iter()
            .filter(|(_, v)| *v == Verdict::Still)
            .map(|(f, _)| f.clone())
            .collect()
    }

    pub(crate) fn shot(&self) -> CardShot {
        let item = self.shown();
        CardShot {
            report: item.report.folder.clone(),
            standing: item.standing.name(),
            page: self.page + 1,
            of: self.items.len(),
            answers: self
                .answers
                .iter()
                .map(|(f, v)| (f.clone(), v.name()))
                .collect(),
            frame: self.on_slot.as_deref() == Some(item.report.folder.as_str()),
        }
    }

    /// Starts reading the shown report's frame off the frame's thread,
    /// once a report.
    pub(crate) fn ask_frame(&mut self, flag_dir: &Path) {
        let folder = self.shown().report.folder.clone();
        if self.frames.contains_key(&folder) || self.landing.contains_key(&folder) {
            return;
        }
        let landing: Landing = Default::default();
        self.landing.insert(folder.clone(), landing.clone());
        let png = flag_dir.join(&folder).join("frame.png");
        let spawned = std::thread::Builder::new()
            .name("flag-card-frame".into())
            .spawn(move || {
                let t = std::time::Instant::now();
                let read = thumbnail(&png);
                tracing::info!(
                    ms = format!("{:.1}", t.elapsed().as_secs_f64() * 1e3),
                    ok = read.is_ok(),
                    "an earlier report's frame read for its card"
                );
                *landing.lock().unwrap_or_else(|e| e.into_inner()) = Some(read);
            });
        if let Err(e) = spawned {
            warn!(%e, "an earlier report's frame wasn't read");
        }
    }

    /// The frames read since, into `images`; true when one landed.
    pub(crate) fn take_frames(&mut self, images: &mut Assets<Image>) -> bool {
        let mut landed = false;
        let done: Vec<String> = self
            .landing
            .iter()
            .filter(|(_, l)| l.lock().unwrap_or_else(|e| e.into_inner()).is_some())
            .map(|(f, _)| f.clone())
            .collect();
        for folder in done {
            let Some(l) = self.landing.remove(&folder) else {
                continue;
            };
            match l.lock().unwrap_or_else(|e| e.into_inner()).take() {
                Some(Ok(image)) => {
                    self.frames.insert(folder, images.add(image));
                    landed = true;
                }
                Some(Err(why)) => {
                    warn!(%folder, %why, "an earlier report's frame won't show on the card")
                }
                None => {}
            }
        }
        landed
    }

    /// The shown page into its entities: the texts, and its frame onto the
    /// slot once read (black till then).
    pub(crate) fn draw(&mut self, commands: &mut Commands, texts: &mut Query<&mut Text>) {
        let Some(ents) = self.ents else {
            return;
        };
        let item = self.shown().clone();
        let set = |texts: &mut Query<&mut Text>, e: Entity, s: String| {
            if let Ok(mut t) = texts.get_mut(e)
                && t.0 != s
            {
                t.0 = s;
            }
        };
        set(
            texts,
            ents.header,
            header(&item, self.page, self.items.len()),
        );
        set(texts, ents.note, note_words(&item));
        set(texts, ents.meta, meta(&item));
        set(texts, ents.claim, claim_words(&item));
        set(
            texts,
            ents.status,
            status(&item, self.answer_of(&item.report.folder), self.items.len()),
        );
        set(texts, ents.hint, hint(!self.stills().is_empty()).to_owned());
        let folder = item.report.folder;
        if self.on_slot.as_ref() != Some(&folder) {
            match self.frames.get(&folder) {
                Some(frame) => {
                    commands
                        .entity(ents.frame)
                        .insert(ImageNode::new(frame.clone()));
                    self.on_slot = Some(folder);
                }
                None if self.on_slot.is_some() => {
                    commands.entity(ents.frame).remove::<ImageNode>();
                    self.on_slot = None;
                }
                None => {}
            }
        }
        self.stale = false;
    }
}

/// A frame's PNG, scaled to the card's slot.
fn thumbnail(png: &Path) -> Result<Image, String> {
    let image = image::open(png).map_err(|e| format!("{}: {e}", png.display()))?;
    Ok(Image::from_dynamic(
        image::DynamicImage::ImageRgba8(letterboxed(&image)),
        true,
        bevy::asset::RenderAssetUsages::RENDER_WORLD,
    ))
}

/// `image` fitted into the card's 16:9 slot with its own shape kept, black
/// bars on the sides it doesn't fill: a capture from a wider window (his
/// 7680x3240 ones) isn't squeezed.
fn letterboxed(image: &image::DynamicImage) -> image::RgbaImage {
    let (w, h) = (CARD_FRAME_W as u32, CARD_FRAME_H as u32);
    let small = image
        .resize(w, h, image::imageops::FilterType::Triangle)
        .to_rgba8();
    let mut slot = image::RgbaImage::from_pixel(w, h, image::Rgba([0, 0, 0, 255]));
    image::imageops::overlay(
        &mut slot,
        &small,
        i64::from((w - small.width()) / 2),
        i64::from((h - small.height()) / 2),
    );
    slot
}

/// The card's first line: its look in our words and the page.
pub(crate) fn header(item: &NearItem, page: usize, of: usize) -> String {
    let what = match item.standing {
        Standing::Shows(l) => look_words(l),
        Standing::Quiet => "You said still an issue",
        Standing::Cleared => "Cleared",
    };
    if of > 1 {
        format!("{what}: {} of {of}", page + 1)
    } else {
        what.to_owned()
    }
}

/// What he wrote, cut to [`NOTE_SHOWN`] characters.
pub(crate) fn note_words(item: &NearItem) -> String {
    match item.report.note.as_deref() {
        Some(n) if n.chars().count() > NOTE_SHOWN => {
            let cut: String = n.chars().take(NOTE_SHOWN).collect();
            format!("\u{201c}{}\u{2026}\u{201d}", cut.trim_end())
        }
        Some(n) => format!("\u{201c}{n}\u{201d}"),
        None => "(no note)".to_owned(),
    }
}

/// When, which build and how far: `2026-11-27 20:00 UTC, build-ad41901,
/// 6.2 m away`.
pub(crate) fn meta(item: &NearItem) -> String {
    let when = item
        .report
        .taken
        .as_deref()
        .filter(|t| t.len() >= 16)
        .map(|t| format!("{} UTC", t[..16].replacen('T', " ", 1)))
        .unwrap_or_else(|| "a time unread".into());
    let build = item.report.build.as_deref().unwrap_or("a build unread");
    let far = match item.distance {
        Some(d) => format!("{d:.1} m away"),
        None => "on this level".into(),
    };
    format!("{when}, {build}, {far}{}", place_words(&item.report.place))
}

/// The session's sentence and box, or nothing.
pub(crate) fn claim_words(item: &NearItem) -> String {
    match (item.says.as_deref(), item.box_id.as_deref()) {
        (Some(s), Some(b)) => format!("The session says: {s} ({b})"),
        (Some(s), None) => format!("The session says: {s}"),
        (None, Some(b)) => format!("The session filed it as {b}"),
        (None, None) => String::new(),
    }
}

/// Whether it's answered, and how to page. The paging words name the
/// d-pad first (AS.2040: the shoulders alone went unseen on chotchki's TV)
/// and stay under the old line's length, which fit the card.
pub(crate) fn status(item: &NearItem, answer: Option<Verdict>, of: usize) -> String {
    let said = match (answer, answerable(item)) {
        (Some(Verdict::Cleared), _) => "Your answer: cleared",
        (Some(Verdict::Still), _) => "Your answer: still an issue",
        (None, false) => "Made on this build: nothing to answer",
        (None, true) => "Not answered yet",
    };
    if of > 1 {
        format!("{said}. D-pad or shoulders: the other reports.")
    } else {
        format!("{said}.")
    }
}

/// The last line: which keys answer the earlier report and which save or
/// drop the new one; once a report is answered still, that Save files a
/// new report linked to those and Cancel keeps the answers alone. Each
/// fits one line of the panel (136 characters ran onto a second).
pub(crate) fn hint(still: bool) -> &'static str {
    if still {
        "Marked still: Enter saves a new report linked to those, with what you type. Esc files nothing new; your answers stay."
    } else {
        "F1 cleared and F2 still an issue answer the earlier report. Enter saves the new one with your note, Esc throws it away."
    }
}

/// Over the fresh frame, its box and Save and Cancel: what he types and
/// saves there is a report of its own (AS.2041).
pub(crate) const NEW_HEAD: &str = "New report";

/// Over the card and its two answers.
pub(crate) const EARLIER_HEAD: &str = "Earlier report here";

/// A centred row of buttons under a column.
fn answer_row() -> Node {
    Node {
        flex_direction: FlexDirection::Row,
        align_items: AlignItems::Center,
        justify_content: JustifyContent::Center,
        column_gap: px(40),
        ..default()
    }
}

/// An answer on screen, clicked.
#[derive(Component, Debug, Clone, Copy)]
pub(crate) struct CardButton(pub(crate) Verdict);

/// The prompt with a card, in two columns so what acts on which is plain
/// (AS.2041: chotchki couldn't always tell whether he was recording a new
/// report or the old one). Left, under [`NEW_HEAD`]: the frame just taken,
/// the text box, Save and Cancel (`buttons` spawns those two). Right, under
/// [`EARLIER_HEAD`]: the card and its two answers. Then a line saying how.
/// The root, the text box, the fresh frame's slot and the card's entities;
/// the answers are spawned with `click` on each.
pub(crate) fn spawn_with_card(
    commands: &mut Commands,
    pen: &Pen,
    labels: Labels,
    root: Entity,
    buttons: &mut dyn FnMut(&mut Commands, Entity, &Pen, Labels),
) -> (Entity, Entity, CardEnts) {
    let theme = &pen.theme;
    let panel = commands
        .spawn((
            Node {
                width: px(PANEL_W),
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Center,
                row_gap: px(18),
                padding: UiRect::axes(px(40), px(28)),
                border: UiRect::all(px(4)),
                border_radius: BorderRadius::all(px(32)),
                ..default()
            },
            BackgroundColor(theme.panel[1]),
            BorderColor::all(theme.gold),
            ChildOf(root),
        ))
        .id();
    let row = commands
        .spawn((
            Node {
                flex_direction: FlexDirection::Row,
                align_items: AlignItems::FlexStart,
                column_gap: px(32),
                ..default()
            },
            ChildOf(panel),
        ))
        .id();
    let left = commands
        .spawn((
            Node {
                width: px(FRESH_W),
                flex_direction: FlexDirection::Column,
                row_gap: px(16),
                ..default()
            },
            ChildOf(row),
        ))
        .id();
    commands.spawn((pen.text(NEW_HEAD, Step::Md, Role::Accent), ChildOf(left)));
    let slot = commands
        .spawn((
            Node {
                width: px(FRESH_W),
                height: px(FRESH_H),
                border: UiRect::all(px(3)),
                ..default()
            },
            BackgroundColor(Color::BLACK),
            BorderColor::all(theme.gold),
            ChildOf(left),
        ))
        .id();
    let field = commands
        .spawn((
            Node {
                width: percent(100),
                padding: UiRect::axes(px(20), px(12)),
                border: UiRect::all(px(3)),
                border_radius: BorderRadius::all(px(16)),
                ..default()
            },
            BackgroundColor(theme.panel[0]),
            BorderColor::all(theme.gold),
            ChildOf(left),
        ))
        .id();
    let input = commands
        .spawn((
            TextInput,
            EditableText {
                max_characters: Some(crate::flags::NOTE_MAX / 4),
                visible_lines: Some(3.0),
                allow_newlines: false,
                cursor_width: 0.12,
                ..default()
            },
            pen.font(Step::Body),
            TextColor(theme.role(Role::Primary)),
            TextLayout::linebreak(LineBreak::WordBoundary),
            TextCursorStyle {
                color: theme.gold,
                ..default()
            },
            Node {
                width: percent(100),
                ..default()
            },
            FocusId(crate::capture_note::NOTE_FOCUS),
            ChildOf(field),
        ))
        .id();
    // Save and Cancel under the new report's box: they act on it alone.
    let news = commands.spawn((answer_row(), ChildOf(left))).id();
    buttons(commands, news, pen, labels);
    let right = commands
        .spawn((
            Node {
                width: px(CARD_W),
                flex_direction: FlexDirection::Column,
                row_gap: px(16),
                ..default()
            },
            ChildOf(row),
        ))
        .id();
    commands.spawn((
        pen.text(EARLIER_HEAD, Step::Md, Role::Accent),
        ChildOf(right),
    ));
    let card = commands
        .spawn((
            Node {
                width: px(CARD_W),
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::FlexStart,
                row_gap: px(10),
                padding: UiRect::all(px(20)),
                border: UiRect::all(px(3)),
                border_radius: BorderRadius::all(px(20)),
                ..default()
            },
            BackgroundColor(theme.panel[0]),
            BorderColor::all(theme.gold),
            ChildOf(right),
        ))
        .id();
    let head = commands
        .spawn((
            Node {
                flex_direction: FlexDirection::Row,
                align_items: AlignItems::Center,
                column_gap: px(14),
                ..default()
            },
            ChildOf(card),
        ))
        .id();
    commands
        .entity(head)
        .with_children(|h| flag_mark(h, theme.gold, 36.0));
    let line = |commands: &mut Commands, parent: Entity, step: Step, role: Role| {
        commands
            .spawn((
                Text::new(""),
                pen.font(step),
                TextColor(pen.theme.role(role)),
                TextLayout::new(Justify::Left, LineBreak::WordBoundary),
                Node {
                    max_width: px(CARD_W - 46.0),
                    ..default()
                },
                ChildOf(parent),
            ))
            .id()
    };
    let header = line(commands, head, Step::Md, Role::Accent);
    let frame = commands
        .spawn((
            Node {
                width: px(CARD_FRAME_W),
                height: px(CARD_FRAME_H),
                border: UiRect::all(px(3)),
                align_self: AlignSelf::Center,
                ..default()
            },
            BackgroundColor(Color::BLACK),
            BorderColor::all(theme.gold_shadow),
            ChildOf(card),
        ))
        .id();
    let note = line(commands, card, Step::Body, Role::Primary);
    let meta = line(commands, card, Step::Caption, Role::Muted);
    let claim = line(commands, card, Step::Body, Role::Accent);
    let status = line(commands, card, Step::Caption, Role::Primary);
    // The two answers under the card: they act on the report it shows.
    let answers = commands.spawn((answer_row(), ChildOf(right))).id();
    for (verdict, face, label) in [
        (Verdict::Cleared, Face::North, "Cleared"),
        (Verdict::Still, Face::West, "Still an issue"),
    ] {
        let button = commands
            .spawn((
                Button,
                CardButton(verdict),
                Node {
                    flex_direction: FlexDirection::Row,
                    align_items: AlignItems::Center,
                    column_gap: px(16),
                    padding: UiRect::axes(px(28), px(10)),
                    border: UiRect::all(px(3)),
                    border_radius: BorderRadius::all(px(40)),
                    ..default()
                },
                BackgroundColor(theme.panel[2]),
                BorderColor::all(theme.gold_bright),
                ChildOf(answers),
            ))
            .observe(crate::capture_note::click_card)
            .id();
        commands.entity(button).with_children(|b| {
            crate::pause::glyph(b, pen, prompt(labels, face));
            b.spawn(pen.text(label, Step::Md, Role::Accent));
        });
    }
    let hint = commands
        .spawn((
            pen.text(hint(false), Step::Caption, Role::Muted),
            ChildOf(panel),
        ))
        .id();
    (
        input,
        slot,
        CardEnts {
            header,
            frame,
            note,
            meta,
            claim,
            status,
            hint,
        },
    )
}

/// Writes `follows` (the reports answered still) into the kept capture in
/// `folder`'s `capture.json`; nothing with none.
pub(crate) fn save_follows(folder: &Path, follows: &[String]) -> Result<(), String> {
    if follows.is_empty() {
        return Ok(());
    }
    let path = folder.join("capture.json");
    let mut json: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&path).map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string())?;
    json["follows"] = serde_json::json!(follows);
    let bytes = serde_json::to_vec_pretty(&json).map_err(|e| e.to_string())?;
    std::fs::write(&path, bytes).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flag_reports::{Place, Report};

    fn item(folder: &str, standing: Standing) -> NearItem {
        NearItem {
            report: Report {
                folder: folder.into(),
                level: "level_205".into(),
                place: Place::Hero([0.0; 3]),
                build: Some("build-old".into()),
                taken: Some("2026-11-27T20:00:58.811Z".into()),
                note: Some("a gate".into()),
            },
            standing,
            distance: Some(2.5),
            says: None,
            box_id: None,
        }
    }

    /// Answers on the card: each kept for its report and the page on to
    /// the next asking without one; this build's own takes none; a second
    /// answer replaces the first; done once each asking is answered.
    #[test]
    fn an_answer_turns_to_the_next_report_asking() {
        let open = Standing::Shows(Look::Open);
        let mut card = Card::new(vec![
            item("a", Standing::Shows(Look::CheckThis)),
            item("b", open),
            item("c", Standing::Shows(Look::ReportedAlready)),
            item("d", Standing::Quiet),
        ])
        .unwrap();
        assert!(Card::new(Vec::new()).is_none());
        assert!(!card.done());
        assert_eq!(card.give(Verdict::Still).as_deref(), Some("a"));
        assert_eq!(card.page, 1, "on to b");
        assert_eq!(card.give(Verdict::Cleared).as_deref(), Some("b"));
        assert!(card.done(), "a and b asked; c and d don't");
        card.turn(1);
        assert_eq!(card.shown().report.folder, "c");
        assert_eq!(card.give(Verdict::Cleared), None, "this build's own");
        card.turn(1);
        assert_eq!(
            card.give(Verdict::Cleared).as_deref(),
            Some("d"),
            "a quiet one can be"
        );
        card.turn(-2);
        assert_eq!(card.shown().report.folder, "b");
        card.turn(-2);
        assert_eq!(card.shown().report.folder, "d", "round the ends");
        card.page = 0;
        card.give(Verdict::Cleared);
        assert_eq!(
            card.answer_of("a"),
            Some(Verdict::Cleared),
            "answered again"
        );
        assert_eq!(card.answers.iter().filter(|a| a.0 == "a").count(), 1);
        assert_eq!(card.stills(), Vec::<String>::new());
        let mut one = Card::new(vec![item("x", Standing::Shows(Look::ReportedAlready))]).unwrap();
        assert!(!one.done(), "nothing asked: never closes by itself");
        assert_eq!(one.give(Verdict::Still), None);
        let shot = card.shot();
        assert_eq!((shot.page, shot.of, shot.frame), (1, 4, false));
    }

    #[test]
    fn the_cards_words() {
        let mut i = item("a", Standing::Shows(Look::CheckThis));
        assert_eq!(header(&i, 0, 3), "Check this: 1 of 3");
        assert_eq!(header(&i, 0, 1), "Check this");
        assert_eq!(meta(&i), "2026-11-27 20:00 UTC, build-old, 2.5 m away");
        assert_eq!(claim_words(&i), "");
        i.says = Some("The gate opens.".into());
        i.box_id = Some("AS.1".into());
        assert_eq!(claim_words(&i), "The session says: The gate opens. (AS.1)");
        i.report.note = Some("x".repeat(300));
        assert_eq!(note_words(&i).chars().count(), NOTE_SHOWN + 3);
        i.report.note = None;
        assert_eq!(note_words(&i), "(no note)");
        assert_eq!(status(&i, None, 1), "Not answered yet.");
        assert!(status(&i, Some(Verdict::Still), 2).starts_with("Your answer: still an issue."));
        assert!(status(&i, None, 2).ends_with("D-pad or shoulders: the other reports."));
        assert!(
            !status(&i, None, 1).contains("D-pad"),
            "one report: no paging words"
        );
        for still in [false, true] {
            assert!(hint(still).chars().count() <= 120, "one line of the panel");
        }
        let own = item("b", Standing::Shows(Look::ReportedAlready));
        assert!(status(&own, None, 1).contains("nothing to answer"));
    }

    /// A wide frame keeps its shape on the card: bars above and below, the
    /// picture across the middle; a 16:9 one fills the slot.
    #[test]
    fn a_wide_frame_is_letterboxed_not_squeezed() {
        let wide = image::DynamicImage::ImageRgb8(image::RgbImage::from_pixel(
            768,
            324,
            image::Rgb([200, 40, 40]),
        ));
        let card = letterboxed(&wide);
        assert_eq!(
            card.dimensions(),
            (CARD_FRAME_W as u32, CARD_FRAME_H as u32)
        );
        let at = |y: u32| card.get_pixel(256, y).0;
        assert_eq!(at(10), [0, 0, 0, 255], "a bar above");
        assert_eq!(at(277), [0, 0, 0, 255], "a bar below");
        assert_eq!(at(144), [200, 40, 40, 255], "the picture between");
        let full = image::DynamicImage::ImageRgb8(image::RgbImage::from_pixel(
            1024,
            576,
            image::Rgb([9, 9, 9]),
        ));
        let card = letterboxed(&full);
        assert_eq!(card.get_pixel(0, 0).0, [9, 9, 9, 255], "no bar at 16:9");
    }

    #[test]
    fn follows_go_into_the_kept_capture() {
        let tmp = tempfile::tempdir().unwrap();
        std::fs::write(
            tmp.path().join("capture.json"),
            r#"{"note": null, "build": "b"}"#,
        )
        .unwrap();
        save_follows(tmp.path(), &[]).unwrap();
        assert!(
            !std::fs::read_to_string(tmp.path().join("capture.json"))
                .unwrap()
                .contains("follows")
        );
        save_follows(tmp.path(), &["a".into(), "b".into()]).unwrap();
        let j: serde_json::Value =
            serde_json::from_slice(&std::fs::read(tmp.path().join("capture.json")).unwrap())
                .unwrap();
        assert_eq!(j["follows"], serde_json::json!(["a", "b"]));
        assert_eq!(j["build"], "b");
    }
}
