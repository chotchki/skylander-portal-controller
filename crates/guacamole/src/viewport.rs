//! `viewportinfo.default` as the camera's scripts keep it (openspec AG.28,
//! AH design decision 5's one writer): the gameplay camera is all script
//! (`CameraSystem.ai`, `CameraControl.ai`), and the native viewport takes
//! the place and turn they leave, its field of view and its far clip. The
//! TV draws from it; the hero's scripts read its facing a frame later, as
//! the original's stick reads the view of the frame before (AG.13).
//!
//! Units are the members': the eye in metres (converted at the member, as
//! every place is), the turn in degrees (facing the way it looks, tilt up
//! from level, so negative looking down), the far clip in feet.
//!
//! Hypotheses here, each with what it rests on:
//! - the picture's height for a field of view f is 2 atan(k tan(f / 2)),
//!   k fixed so 68 gives AG.13's 53.9605° (the capture's projection, at
//!   16:9); every camera level 213 defines has 68, so only that value is
//!   measured;
//! - the view converter projects onto a 1280 x 720 screen (the PS3's 720p
//!   picture) whose origin is its top-left corner, x right and y down: the
//!   container sprite's `screen width` and `screen height`, read nowhere
//!   live. Only the framing zoom reads the projection, and with one target
//!   near the picture's middle it zooms by none of it (AG.13: the eye kept
//!   camera 0's distance to 8.7e-5 m at every record but the rock slide's
//!   shake);
//! - its roll turns the picture about the way it looks, clockwise as seen
//!   from the eye for a positive roll; level 213's camera writes 0 every
//!   frame, so no roll is measured;
//! - an actor is on screen (`positionmeasurement.collision` against it,
//!   openspec AH.150) when its pivot is in front of the eye, no farther
//!   along the view than the far clip, and lands inside the picture: the
//!   pivot standing for the actor where the engine may test its bounds (one
//!   whose pivot is just off the edge, its body showing, reads off here),
//!   the picture's sides set by the 16:9 screen above (only the shape
//!   counts, not the pixels) and its top and bottom by the measured field
//!   of view. No oracle read of the test exists.

use bevy::math::{Quat, Vec3};
use bevy::transform::components::Transform;
use guac_motion::camera::{CameraDef, GameCamera, LookFrom, View};

use crate::script_engine::{Angles, direction};

/// The container sprite's size, pixels (a hypothesis: the module docs).
pub const SCREEN_WIDTH: f32 = 1280.0;
pub const SCREEN_HEIGHT: f32 = 720.0;

/// Every level 213 camera's field of view (`_FOV`), degrees.
pub const FOV: f32 = 68.0;

/// Who stands for the viewport: until the camera's scripts place it, and
/// again once they stop (for good) or the hero falls back (until the next
/// hero's scripts join, openspec AG.211), the TV's own camera does (its view
/// the engine's).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Source {
    #[default]
    Engine,
    Scripts,
    /// The scripts' camera stopped in play, or the hero fell back: the TV's
    /// chain has the view, for good or until a hero's join (openspec
    /// AG.211), and a write to the viewport goes nowhere meanwhile.
    HandedBack,
}

/// The viewport's state (the module docs).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Viewport {
    pub eye: Vec3,
    pub angles: Angles,
    /// `field of view`, degrees.
    pub fov: f32,
    /// `far clip`, feet.
    pub far_clip: f32,
    /// The view converter's world position, metres.
    pub converter: Vec3,
    pub source: Source,
}

impl Default for Viewport {
    fn default() -> Self {
        Self {
            eye: Vec3::ZERO,
            angles: Angles::default(),
            fov: FOV,
            far_clip: 500.0,
            converter: Vec3::ZERO,
            source: Source::Engine,
        }
    }
}

impl Viewport {
    /// Whether the scripts' writes stand for the view.
    pub fn scripted(&self) -> bool {
        self.source == Source::Scripts
    }

    /// A script wrote it: the scripts hold the view, unless it was handed
    /// back; `false` when the write goes nowhere.
    pub fn take(&mut self) -> bool {
        match self.source {
            Source::HandedBack => false,
            _ => {
                self.source = Source::Scripts;
                true
            }
        }
    }

    /// The unit vector it looks along, its tilt up from level.
    pub fn forward(&self) -> Vec3 {
        direction(self.angles.facing, self.angles.tilt)
    }

    /// The picture's height, degrees.
    pub fn fov_y(&self) -> f32 {
        fov_y(self.fov)
    }

    /// The far clip, metres.
    pub fn far(&self) -> f32 {
        self.far_clip * crate::script_engine::METRES_PER_FOOT
    }

    /// Its turn: looking along [`Self::forward`] with up as near the
    /// world's as it can be, turned about the way it looks by its roll.
    pub fn rotation(&self) -> Quat {
        let look = Transform::IDENTITY.looking_to(self.forward(), Vec3::Y);
        look.rotation * Quat::from_rotation_z(-self.angles.roll.to_radians())
    }

    /// What the TV's camera entity takes: one writer of its place and turn.
    pub fn transform(&self) -> Transform {
        Transform::from_translation(self.eye).with_rotation(self.rotation())
    }

    /// Where `p` lands on the screen, pixels from its top-left corner;
    /// `None` at or behind the eye.
    pub fn project(&self, p: Vec3) -> Option<(f32, f32)> {
        let local = self.rotation().inverse() * (p - self.eye);
        let depth = -local.z;
        if depth <= 0.0 {
            return None;
        }
        let tan_y = (self.fov_y().to_radians() * 0.5).tan();
        let tan_x = tan_y * SCREEN_WIDTH / SCREEN_HEIGHT;
        let nx = local.x / (depth * tan_x);
        let ny = local.y / (depth * tan_y);
        Some((
            (nx + 1.0) * 0.5 * SCREEN_WIDTH,
            (1.0 - ny) * 0.5 * SCREEN_HEIGHT,
        ))
    }

    /// The point 1 m in front of the eye that lands at `(x, y)` on the
    /// screen, pixels from its top-left corner: [`Viewport::project`] turned
    /// about, so the line from the eye through it holds everything that
    /// lands there (openspec AS.76: a turret's pointer picking what it's
    /// on).
    pub fn unproject(&self, x: f32, y: f32) -> Vec3 {
        let tan_y = (self.fov_y().to_radians() * 0.5).tan();
        let tan_x = tan_y * SCREEN_WIDTH / SCREEN_HEIGHT;
        let nx = x / SCREEN_WIDTH * 2.0 - 1.0;
        let ny = 1.0 - y / SCREEN_HEIGHT * 2.0;
        self.eye + self.rotation() * Vec3::new(nx * tan_x, ny * tan_y, -1.0)
    }

    /// Whether `p` is on screen (the module docs' hypothesis): in front of
    /// the eye, within the far clip along the view, inside the picture.
    pub fn shows(&self, p: Vec3) -> bool {
        let depth = (p - self.eye).dot(self.forward());
        if depth > self.far() {
            return false;
        }
        self.project(p).is_some_and(|(x, y)| {
            (0.0..=SCREEN_WIDTH).contains(&x) && (0.0..=SCREEN_HEIGHT).contains(&y)
        })
    }
}

/// The picture's height, degrees, for a field of view of `fov` (the module
/// docs' hypothesis, exact at [`FOV`]).
pub fn fov_y(fov: f32) -> f32 {
    let measured = (guac_motion::camera::FOV_Y.to_radians() * 0.5).tan();
    let k = measured / (FOV.to_radians() * 0.5).tan();
    2.0 * (k * (fov.to_radians() * 0.5).tan()).atan().to_degrees()
}

/// A screen position packed as the scripts hold one: x the high half, y
/// the low, each 12.4 fixed point held to 16 bits.
pub fn pack_screen(x: f32, y: f32) -> u32 {
    let half = |v: f32| (v * 16.0).trunc().clamp(-32768.0, 32767.0) as i16 as u16;
    u32::from(half(x)) << 16 | u32::from(half(y))
}

/// [`pack_screen`] undone: x and y, pixels.
pub fn unpack_screen(s: u32) -> (f32, f32) {
    let half = |v: u32| f32::from(v as u16 as i16) / 16.0;
    (half(s >> 16), half(s))
}

/// The view the camera's scripts left, as the TV draws it: their eye and
/// turn, looking at the point along it nearest his feet (where the chain
/// would aim), their picture and far clip.
pub fn scripts_view(v: &Viewport, feet: Option<Vec3>) -> View {
    let forward = v.forward();
    let along = feet.map_or(10.0, |f| (f - v.eye).dot(forward)).max(1.0);
    View {
        eye: v.eye,
        aim: v.eye + forward * along,
        fov_y: v.fov_y(),
        far_clip: v.far_clip,
    }
}

/// What makes a drawn view look at nothing, if anything (openspec AS.1135):
/// a forward within a degree of straight up or down, or an aim behind the
/// eye; or (AS.1150) the scripts' turn for it measured from a point onto
/// itself where its eye stands (`onto`, [`crate::scripts::ScriptWorld::onto_itself`]'s
/// points). A guard for the log, not a fix: the next such view names its rig.
pub fn degenerate(eye: Vec3, forward: Vec3, aim: Vec3, onto: &[Vec3]) -> Option<&'static str> {
    let vertical = 1.0f32.to_radians().cos();
    if onto.iter().any(|p| eye.distance(*p) < 0.01) {
        Some("a look from its eye onto itself")
    } else if forward.y >= vertical {
        Some("straight up")
    } else if forward.y <= -vertical {
        Some("straight down")
    } else if (aim - eye).dot(forward) < 0.0 {
        Some("its target behind it")
    } else {
        None
    }
}

/// Whether a look from `from` to `to` is from a point onto itself (openspec
/// AS.1150): the two within a millimetre, so no turn between them means
/// anything.
pub fn onto_itself(from: Vec3, to: Vec3) -> bool {
    from.distance_squared(to) < 1e-6
}

/// The chain at rest where `view` stands, his feet at `feet` (openspec
/// AG.28: the view handed back from where it stood): its follow point at
/// his feet's height under the point of the view's line nearest them across
/// the ground, a camera of its own whose eye sits at the view's and whose
/// aim is that point, so its first frame draws the view unmoved and its
/// follow point then closes on his feet as the chain's does.
pub fn chain_from(view: &View, feet: Vec3) -> GameCamera {
    let foot = guac_motion::tuning::FOOT;
    let look = (view.aim - view.eye).normalize_or_zero();
    let across = look.with_y(0.0);
    let along = if across.length_squared() > 1e-8 {
        ((feet - view.eye).dot(across) / across.length_squared()).max(0.1)
    } else {
        (view.aim - view.eye).length()
    };
    let aim = view.eye + look * along;
    let follow = aim.with_y(feet.y);
    let back = view.eye - follow;
    let distance = back.length().max(1e-3);
    let def = CameraDef {
        id: u32::MAX,
        distance: distance / foot,
        pitch: (back.y / distance).clamp(-1.0, 1.0).asin().to_degrees(),
        look_from: LookFrom::Heading(guac_motion::camera::bearing(back)),
        look_at: (aim.y - feet.y) / foot,
        fov_y: view.fov_y,
        far_clip: view.far_clip,
    };
    GameCamera::resting(def, follow, feet, feet)
}

/// How far the view is drained of colour, 0 to 1 (openspec AS.2847): the
/// viewport's black and white effect's `level` as the scripts leave it, a
/// percent (level 210's flat world 60, slid to 0 as a post turns it real).
/// The effect itself is an object cell reading nothing, so the scripts'
/// write lands on `level` kept beneath it ([`guac_script::Vm::value_cell_beneath`]).
/// 0 on a level that never sets it.
pub fn drain(vm: &guac_script::Vm) -> f32 {
    let effect = guac_script::MemberId::named("viewportinfo", "black and white effect");
    let level = guac_script::MemberId::named("viewportblackandwhiteeffectinfo", "level");
    match vm.value_cell_beneath(effect, level) {
        Some(guac_script::Value::Float(p)) => (p / 100.0).clamp(0.0, 1.0),
        Some(guac_script::Value::Int(p)) => (p as f32 / 100.0).clamp(0.0, 1.0),
        _ => 0.0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 68 is AG.13's 53.9605° high; a wider field is a taller picture.
    #[test]
    fn the_field_of_view_68_is_the_measured_picture() {
        assert!((fov_y(68.0) - 53.9605).abs() < 1e-4, "{}", fov_y(68.0));
        assert!(fov_y(80.0) > fov_y(68.0));
        assert!(fov_y(0.0).abs() < 1e-6);
    }

    /// openspec AS.76: a place on the screen unprojects to a point that
    /// projects back to it, 1 m ahead along the view's depth, and a packed
    /// screen place unpacks to what was packed, negatives too.
    #[test]
    fn a_screen_place_goes_back_through_the_view() {
        let mut v = Viewport {
            eye: Vec3::new(3.0, 4.0, 5.0),
            ..Viewport::default()
        };
        v.angles.facing = 30.0;
        v.angles.tilt = -10.0;
        for (x, y) in [(640.0, 360.0), (10.0, 700.0), (1200.0, 20.0)] {
            let p = v.unproject(x, y);
            let (px, py) = v.project(p).unwrap();
            assert!((px - x).abs() < 0.01 && (py - y).abs() < 0.01, "{px} {py}");
            assert!(((p - v.eye).dot(v.forward()) - 1.0).abs() < 1e-4);
        }
        assert_eq!(unpack_screen(pack_screen(-100.0, 37.5)), (-100.0, 37.5));
    }

    /// What it looks at lands in the screen's middle; a point above it
    /// higher up, one to its right further right; one behind it nowhere.
    #[test]
    fn a_point_projects_where_the_view_shows_it() {
        let v = Viewport {
            eye: Vec3::new(1.0, 2.0, 3.0),
            angles: Angles {
                facing: 15.0,
                tilt: -23.36,
                roll: 0.0,
            },
            ..Viewport::default()
        };
        let ahead = v.eye + v.forward() * 10.0;
        let (x, y) = v.project(ahead).unwrap();
        assert!(
            (x - 640.0).abs() < 1e-3 && (y - 360.0).abs() < 1e-3,
            "{x} {y}"
        );
        let (_, up) = v.project(ahead + Vec3::Y).unwrap();
        assert!(up < 360.0, "{up}");
        // Right of the view, facing 15°, is the heading -75°'s way: a
        // heading grows to the left (+x at 90° is left of +z at 0°).
        let (right, _) = v.project(ahead + direction(-75.0, 0.0)).unwrap();
        assert!(right > 640.0, "{right}");
        let (left, _) = v.project(ahead + direction(105.0, 0.0)).unwrap();
        assert!(left < 640.0, "{left}");
        assert_eq!(v.project(v.eye - v.forward()), None);
        // The edge of the picture is half its height off the middle.
        let half = (v.fov_y() * 0.5).to_radians();
        let edge = Quat::from_axis_angle(v.rotation() * Vec3::X, half) * v.forward();
        let (_, top) = v.project(v.eye + edge * 10.0).unwrap();
        assert!(top.abs() < 1e-2, "{top}");
    }

    /// Its transform looks the way its turn names, not back down it, and
    /// stays upright.
    #[test]
    fn the_transform_looks_along_its_turn() {
        let v = Viewport {
            angles: Angles {
                facing: 195.0,
                tilt: -30.0,
                roll: 0.0,
            },
            ..Viewport::default()
        };
        let fwd = v.transform().forward();
        assert!((fwd.as_vec3() - direction(195.0, -30.0)).length() < 1e-5);
        assert!(v.transform().up().y > 0.0);
    }

    #[test]
    fn a_screen_position_packs_its_halves_in_sixteenths() {
        assert_eq!(pack_screen(640.0, 360.0), (640 * 16) << 16 | (360 * 16));
        assert_eq!(pack_screen(-1.0, 0.5) >> 16, u32::from((-16i16) as u16));
        assert_eq!(pack_screen(5000.0, 0.0) >> 16, 0x7FFF);
    }

    /// AH.150's on-screen test: what it looks at is on screen; behind the
    /// eye, past the far clip, past either side, the top or the bottom it
    /// isn't; the sides are the 16:9 picture's, wider than its height.
    #[test]
    fn a_point_is_on_screen_inside_the_picture_and_the_far_clip() {
        let v = Viewport {
            eye: Vec3::new(1.0, 2.0, 3.0),
            angles: Angles {
                facing: 15.0,
                tilt: -23.36,
                roll: 0.0,
            },
            far_clip: 100.0,
            ..Viewport::default()
        };
        let at = |d: f32| v.eye + v.forward() * d;
        assert!(v.shows(at(10.0)));
        assert!(!v.shows(at(-10.0)), "behind the eye");
        // 100 ft is 30.48 m.
        assert!(v.shows(at(30.4)) && !v.shows(at(30.6)), "the far clip");
        let right = v.rotation() * Vec3::X;
        let up = v.rotation() * Vec3::Y;
        let half_y = (v.fov_y() * 0.5).to_radians().tan();
        let half_x = half_y * SCREEN_WIDTH / SCREEN_HEIGHT;
        let side = |k: f32| at(10.0) + right * (10.0 * half_x * k);
        assert!(
            v.shows(side(0.99)) && !v.shows(side(1.01)),
            "the right side"
        );
        assert!(
            v.shows(side(-0.99)) && !v.shows(side(-1.01)),
            "the left side"
        );
        let top = |k: f32| at(10.0) + up * (10.0 * half_y * k);
        assert!(v.shows(top(0.99)) && !v.shows(top(1.01)), "the top");
        assert!(v.shows(top(-0.99)) && !v.shows(top(-1.01)), "the bottom");
        // Past the picture's height but inside its width: off at the top,
        // on at the side.
        assert!(!v.shows(top(1.5)) && v.shows(side(1.5 * half_y / half_x)));
    }

    /// Handed back, the scripts don't take it again.
    #[test]
    fn handed_back_the_view_stays_the_tvs() {
        let mut v = Viewport::default();
        assert!(!v.scripted());
        assert!(v.take() && v.scripted());
        v.source = Source::HandedBack;
        assert!(!v.take() && !v.scripted());
    }

    /// openspec AS.1135: straight up or down within a degree, or a target
    /// behind the eye, is caught; a view looking down at him isn't.
    /// AS.1150: a look onto itself at the eye is caught too.
    #[test]
    fn a_view_looking_at_nothing_is_caught() {
        let eye = Vec3::new(23.3, 21.1, 131.1);
        assert_eq!(
            degenerate(eye, Vec3::Y, eye + Vec3::Y, &[]),
            Some("straight up")
        );
        assert_eq!(
            degenerate(eye, -Vec3::Y, eye - Vec3::Y, &[]),
            Some("straight down")
        );
        let tilt = |deg: f32| {
            let r = deg.to_radians();
            Vec3::new(0.0, r.sin(), -r.cos())
        };
        assert_eq!(degenerate(eye, tilt(89.5), eye, &[]), Some("straight up"));
        assert_eq!(degenerate(eye, tilt(88.5), eye + tilt(88.5), &[]), None);
        let f = tilt(-30.0);
        assert_eq!(degenerate(eye, f, eye + f * 10.0, &[]), None);
        assert_eq!(
            degenerate(eye, f, eye - f * 10.0, &[]),
            Some("its target behind it")
        );
        // openspec AS.1150: the scripts' turn measured from a point onto
        // itself at the eye, whatever way the view then looks; elsewhere,
        // or further than a centimetre off, not.
        assert_eq!(
            degenerate(eye, f, eye + f * 10.0, &[eye + Vec3::X * 0.005]),
            Some("a look from its eye onto itself")
        );
        assert_eq!(
            degenerate(eye, f, eye + f * 10.0, &[Vec3::ZERO, eye + Vec3::X * 0.05]),
            None
        );
    }
}
