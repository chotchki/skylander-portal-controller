//! A particle's life on generators built here (AH.87), the quads it draws,
//! the material it draws with and the particles' own random numbers.

use bevy::math::Mat4;
use guac_ir::model::{Filter, Sampler, Transform, Wrap};
use guac_ir::particle::Texture;
use guac_ir::shading::DirectionalLight;

use super::*;
use crate::character::CharacterMaterial;
use crate::level_scene::{LevelFog, LevelLights, view_scene};

const IDENTITY: Transform = Transform {
    translation: [0.0; 3],
    rotation: [0.0, 0.0, 0.0, 1.0],
    scale: [1.0; 3],
};

const STILL: Frame = Frame {
    at: Vec3::ZERO,
    turn: Quat::IDENTITY,
    scale: 1.0,
};

fn keyed<T: Copy>(start: T, mid: T, end: T, zero: T) -> Keyed<T> {
    Keyed {
        start,
        start_random: zero,
        mid,
        mid_random: zero,
        end,
        end_random: zero,
    }
}

/// A stream: 50 a second, at most 24, living 0.4 s, born still at the
/// generator's place, no drag or gravity; its colour and size keyed with a
/// middle a quarter of the way.
fn stream() -> Sprite {
    Sprite {
        spawn_rate: 50.0,
        max_alive: 24,
        lifespan: 0.4,
        lifespan_random: 0.0,
        max_distance: 30.0,
        midpoint_percent: 25.0,
        next_gen_scale: 1.0,
        volume: Some(Volume::Box),
        volume_size: [0.0; 3],
        uniform: false,
        inherits_translation: false,
        direction: Some(Direction::Orientation),
        speed: 0.0,
        speed_random: 0.0,
        spread: 0.0,
        drag: [0.0; 3],
        gravity: [0.0; 3],
        colour: keyed([127, 64, 0, 255], [127, 32, 0, 128], [0, 0, 0, 0], [0; 4]),
        size: keyed([0.4; 3], [0.8; 3], [0.0; 3], [0.0; 3]),
        rotation: 0.0,
        rotation_random: 0.0,
        spin: keyed(0.0, 0.0, 0.0, 0.0),
        random_spin_direction: false,
        view_alignment: 0,
    }
}

fn generator(kind: Kind) -> Generator {
    Generator {
        blend: Blend::Add,
        overlay_layer: 5,
        bloom: 0.0,
        offset: IDENTITY,
        start_delay: 0.0,
        texture: Some(Texture {
            texture: "textures/x.ktx2".into(),
            image: "particles/textures/x.png".into(),
            sampler: Sampler {
                wrap_u: Wrap::Clamp,
                wrap_v: Wrap::Clamp,
                mag: Filter::Linear,
                min: Filter::Linear,
                mip: Some(Filter::Linear),
            },
        }),
        kind,
    }
}

/// `steps` frames of `dt`, on one seed so a run's particles repeat.
fn run(state: &mut GeneratorState, g: &Generator, on: bool, steps: usize, dt: f32) {
    let mut rng = Cosmetic::new(7);
    for _ in 0..steps {
        state.step(g, STILL, on, dt, &mut rng);
    }
}

#[test]
fn a_stream_makes_its_rate_and_each_particle_dies_at_the_end_of_its_life() {
    let g = generator(Kind::Sprite(stream()));
    let mut s = GeneratorState::default();
    // A tenth of a second at 50 a second: 5, the carry kept between frames.
    run(&mut s, &g, true, 10, 0.01);
    assert_eq!((s.particles.len(), s.made), (5, 5));
    // Its first came once a whole one was owed, at the end of the second
    // frame, so it's 0.08 s old.
    let oldest = s.particles.iter().map(|p| p.age).fold(0.0, f32::max);
    assert!((oldest - 0.08).abs() < 1e-4, "{oldest}");
    // Taken off having made 5, it goes on making them to its most, 24,
    // and stops; each dies at 0.4 s.
    let mut off = s.clone();
    run(&mut off, &g, false, 100, 0.01);
    assert_eq!(off.made, 24);
    assert!(off.particles.is_empty(), "every one's life is over");
    assert!(!off.live());
    // On, a full life's worth stays alive: 50 a second for 0.4 s, give or
    // take the one being born as the oldest dies.
    run(&mut s, &g, true, 100, 0.01);
    assert!(
        (20..=21).contains(&s.particles.len()),
        "{}",
        s.particles.len()
    );
    assert!(s.particles.iter().all(|p| p.age < p.life));
}

/// openspec AS.627: a slow stream taken off long before its most is made
/// (Slam Bam's entry's `waterRing`: 2 a second, 50 most, 1 s lives) makes
/// what it owes for one life after it stops, then nothing, and is spent a
/// life later: not the 24 s its most would take at its rate.
#[test]
fn a_slow_stream_taken_off_stops_making_after_one_life() {
    let mut sprite = stream();
    sprite.spawn_rate = 2.0;
    sprite.max_alive = 50;
    sprite.lifespan = 1.0;
    let g = generator(Kind::Sprite(sprite));
    let mut s = GeneratorState::default();
    run(&mut s, &g, true, 60, 1.0 / 60.0);
    assert_eq!(s.made, 2);
    let mut off = s.clone();
    run(&mut off, &g, false, 60, 1.0 / 60.0);
    assert!((2..=4).contains(&off.made), "{} made in its life", off.made);
    let made = off.made;
    run(&mut off, &g, false, 66, 1.0 / 60.0);
    assert_eq!(off.made, made, "none after a life off");
    assert!(!off.live(), "spent a life after its last");
}

#[test]
fn a_stream_holds_at_its_most_alive() {
    let mut sprite = stream();
    sprite.lifespan = 2.0;
    let g = generator(Kind::Sprite(sprite));
    let mut s = GeneratorState::default();
    run(&mut s, &g, true, 100, 0.01);
    assert_eq!(s.particles.len(), 24, "50 a second for 1 s, held at 24");
}

/// A burst makes its most at once; on, it fills its room again at once as
/// they die (openspec AS.17: a level's placed falling dust); taken off, it
/// makes none past its most.
#[test]
fn a_burst_makes_its_most_at_once_and_refills_only_while_on() {
    let mut sprite = stream();
    sprite.spawn_rate = 9999.0;
    sprite.max_alive = 3;
    sprite.lifespan = 0.3;
    let g = generator(Kind::Sprite(sprite));
    let mut s = GeneratorState::default();
    // A frame of no time still fills it: it doesn't wait on its rate.
    run(&mut s, &g, true, 1, 0.0);
    assert_eq!((s.particles.len(), s.made), (3, 3));
    let mut off = s.clone();
    // On past their 0.3 s: the three die and three more come at once, so
    // three are alive every frame.
    for _ in 0..30 {
        run(&mut s, &g, true, 1, 1.0 / 60.0);
        assert_eq!(s.particles.len(), 3);
    }
    assert_eq!(s.made, 6);
    // Taken off after its first frame, its three live out their 0.3 s and
    // none comes after.
    run(&mut off, &g, false, 30, 1.0 / 60.0);
    assert_eq!((off.particles.len(), off.made), (0, 3));
    // Taken off before it made any, it still makes its most once.
    let mut late = GeneratorState::default();
    run(&mut late, &g, false, 30, 1.0 / 60.0);
    assert_eq!(late.made, 3);
}

/// AS.17's review: a burst that's on fills each place as its particle
/// dies, not once the last of them is gone, so lives drawn apart still
/// keep its most alive every frame (the orb's one glow, a level's falling
/// dust at 3-3.2 s a life).
#[test]
fn a_burst_on_refills_each_particle_as_it_dies() {
    let mut sprite = stream();
    sprite.spawn_rate = 9999.0;
    sprite.max_alive = 4;
    sprite.lifespan = 0.3;
    sprite.lifespan_random = 0.3;
    let g = generator(Kind::Sprite(sprite));
    let mut s = GeneratorState::default();
    let mut rng = Cosmetic::new(7);
    s.step(&g, STILL, true, 0.0, &mut rng);
    let lives: Vec<f32> = s.particles.iter().map(|p| p.life).collect();
    assert!(
        lives.iter().any(|l| (l - lives[0]).abs() > 0.02),
        "the lives drawn apart: {lives:?}"
    );
    for frame in 0..60 {
        s.step(&g, STILL, true, 1.0 / 60.0, &mut rng);
        assert_eq!(s.particles.len(), 4, "frame {frame}");
    }
    // A second's worth at 0.3-0.6 s a life: each place filled again two
    // or three times.
    assert!((10..=16).contains(&s.made), "{}", s.made);
}

#[test]
fn nothing_comes_before_its_start_delay() {
    let mut g = generator(Kind::Sprite(stream()));
    g.start_delay = 0.2;
    let mut s = GeneratorState::default();
    run(&mut s, &g, true, 19, 0.01);
    assert_eq!(s.made, 0);
    run(&mut s, &g, true, 11, 0.01);
    assert!(s.made > 0);
}

#[test]
fn colour_and_size_run_start_to_middle_to_end_over_a_life() {
    let s = stream();
    let mid = midpoint(s.midpoint_percent);
    assert_eq!(mid, Some(0.25));
    assert_eq!(
        keyed_colour(&s.colour, 0.0, mid, 0.0),
        [127.0, 64.0, 0.0, 255.0]
    );
    assert_eq!(
        keyed_colour(&s.colour, 0.25, mid, 0.0),
        [127.0, 32.0, 0.0, 128.0]
    );
    assert_eq!(keyed_colour(&s.colour, 1.0, mid, 0.0), [0.0; 4]);
    // Halfway from the middle to the end.
    assert_eq!(
        keyed_colour(&s.colour, 0.625, mid, 0.0),
        [63.5, 16.0, 0.0, 64.0]
    );
    assert_eq!(keyed_size(&s.size, 0.125, mid, 0.0), [0.6; 3]);
    assert_eq!(keyed_size(&s.size, 0.625, mid, 0.0), [0.4; 3]);
    // A negative midpoint has none: start to end.
    assert_eq!(midpoint(-50.0), None);
    assert_eq!(keyed_size(&s.size, 0.5, None, 0.0), [0.2; 3]);
    // A draw takes each key that much of its randomness.
    let mut k = s.size;
    k.start_random = [0.2; 3];
    assert_eq!(keyed_size(&k, 0.0, mid, 0.5), [0.5; 3]);
    let mut c = s.colour;
    c.start_random = [200, 0, 0, 0];
    assert_eq!(keyed_colour(&c, 0.0, mid, 1.0)[0], 255.0, "held to a code");
}

#[test]
fn gravity_pulls_down_where_positive_and_drag_slows() {
    let mut sprite = stream();
    sprite.max_alive = 1;
    sprite.spawn_rate = 9999.0;
    sprite.lifespan = 10.0;
    sprite.speed = 2.0;
    // Along the generator's turn, here +Z.
    sprite.gravity = [10.0; 3];
    let g = generator(Kind::Sprite(sprite.clone()));
    let mut s = GeneratorState::default();
    run(&mut s, &g, true, 100, 0.01);
    let p = &s.particles[0];
    assert!(p.velocity.y < -9.0 && p.at.y < -4.0, "{p:?}");
    assert!((p.velocity.z - 2.0).abs() < 1e-4);
    sprite.gravity = [0.0; 3];
    sprite.drag = [1.0; 3];
    let g = generator(Kind::Sprite(sprite));
    let mut s = GeneratorState::default();
    run(&mut s, &g, true, 100, 0.01);
    let v = s.particles[0].velocity.z;
    assert!(v < 2.0 * 0.4 && v > 0.0, "{v}");
}

#[test]
fn a_particle_that_moves_with_its_emitter_keeps_its_place_on_it() {
    let mut sprite = stream();
    sprite.inherits_translation = true;
    let g = generator(Kind::Sprite(sprite.clone()));
    let mut rng = Cosmetic::new(1);
    let mut s = GeneratorState::default();
    let view = View {
        right: Vec3::X,
        up: Vec3::Y,
        eye: Vec3::new(0.0, 0.0, 10.0),
    };
    s.step(&g, STILL, true, 0.1, &mut rng);
    let moved = Frame {
        at: Vec3::new(5.0, 0.0, 0.0),
        ..STILL
    };
    let seg = segment(&s, &g, moved, view, Vec3::ZERO, 0).unwrap();
    let centre: Vec3 = seg.positions[..4]
        .iter()
        .map(|p| Vec3::from_array(*p))
        .sum::<Vec3>()
        / 4.0;
    assert!((centre - moved.at).length() < 1e-4, "{centre}");
    // One that doesn't stays where it was born.
    sprite.inherits_translation = false;
    let g = generator(Kind::Sprite(sprite));
    let mut s = GeneratorState::default();
    s.step(&g, STILL, true, 0.1, &mut rng);
    let seg = segment(&s, &g, moved, view, Vec3::ZERO, 0).unwrap();
    let centre: Vec3 = seg.positions[..4]
        .iter()
        .map(|p| Vec3::from_array(*p))
        .sum::<Vec3>()
        / 4.0;
    assert!(centre.length() < 1e-4, "{centre}");
}

#[test]
fn its_turn_on_the_emitter_sends_it_up_at_a_tilt_of_90() {
    let mut sprite = stream();
    sprite.spawn_rate = 9999.0;
    sprite.max_alive = 1;
    sprite.speed = 3.0;
    let mut g = generator(Kind::Sprite(sprite));
    // The eruption's head and its column: tilt 90, as the extract turns it.
    g.offset.rotation = Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2).to_array();
    let mut s = GeneratorState::default();
    run(&mut s, &g, true, 1, 0.01);
    let v = s.particles[0].velocity;
    assert!((v - Vec3::new(0.0, 3.0, 0.0)).length() < 1e-4, "{v}");
}

#[test]
fn each_particle_is_a_quad_facing_the_camera_in_its_colour_now() {
    let g = generator(Kind::Sprite(stream()));
    let mut s = GeneratorState::default();
    run(&mut s, &g, true, 10, 0.01);
    let view = View {
        right: Vec3::X,
        up: Vec3::Y,
        eye: Vec3::new(0.0, 0.0, 10.0),
    };
    let seg = segment(&s, &g, STILL, view, Vec3::new(0.0, 0.0, -1.0), 3).unwrap();
    assert_eq!(seg.material, 3);
    assert_eq!(seg.positions.len(), 4 * s.particles.len());
    assert_eq!(seg.indices.len(), 6 * s.particles.len());
    // Wound counter-clockwise toward the eye, so a one-sided key draws it.
    for tri in seg.indices.chunks(3) {
        let [a, b, c] =
            [tri[0], tri[1], tri[2]].map(|i| Vec3::from_array(seg.positions[usize::from(i)]));
        assert!((b - a).cross(c - a).z > 0.0);
    }
    // From its origin: every corner sits a metre nearer the eye than the
    // particles, which stand at the level's origin.
    assert!(seg.positions.iter().all(|p| (p[2] - 1.0).abs() < 1e-5));
    // The youngest, 0.01 s into a 0.4 s life, is nearly its start colour.
    let colours = seg.colors.as_ref().unwrap();
    assert!(colours.iter().any(|c| c[0] == 127 && c[1] >= 60));
    assert!(seg.tangents.is_some() && seg.uvs.len() == 1);
}

#[test]
fn a_quad_in_its_generators_plane_still_faces_the_eye() {
    let mut sprite = stream();
    sprite.view_alignment = 1;
    let g = generator(Kind::Sprite(sprite));
    let mut s = GeneratorState::default();
    run(&mut s, &g, true, 5, 0.01);
    for eye in [Vec3::new(0.0, 10.0, 0.0), Vec3::new(0.0, -10.0, 0.0)] {
        let view = View {
            right: Vec3::X,
            up: Vec3::NEG_Z,
            eye,
        };
        let seg = segment(&s, &g, STILL, view, Vec3::ZERO, 0).unwrap();
        let [a, b, c] =
            [0, 1, 2].map(|i| Vec3::from_array(seg.positions[usize::from(seg.indices[i])]));
        assert!((b - a).cross(c - a).dot(eye) > 0.0, "{eye}");
    }
}

/// AS.2111: a view-aligned-1 quad lies across its emitter's up whatever
/// the generator's own turn (AE.22's frame draws a hero's under-glow flat
/// under an identity frame); the emitter's turn tilts it.
#[test]
fn a_quad_in_its_generators_plane_lies_across_its_emitters_up() {
    let mut sprite = stream();
    sprite.view_alignment = 1;
    sprite.size = keyed([1.0; 3], [1.0; 3], [1.0; 3], [0.0; 3]);
    sprite.rotation_random = 6.0;
    let view = View {
        right: Vec3::X,
        up: Vec3::Y,
        eye: Vec3::new(3.0, 2.0, 10.0),
    };
    let quarter = Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2);
    for offset in [Quat::IDENTITY, quarter] {
        let mut g = generator(Kind::Sprite(sprite.clone()));
        g.offset.rotation = offset.to_array();
        let mut s = GeneratorState::default();
        run(&mut s, &g, true, 5, 0.01);
        let seg = segment(&s, &g, STILL, view, Vec3::ZERO, 0).unwrap();
        let ys: Vec<f32> = seg.positions.iter().map(|p| p[1]).collect();
        let spread = |v: &[f32]| {
            v.iter().cloned().fold(f32::MIN, f32::max) - v.iter().cloned().fold(f32::MAX, f32::min)
        };
        assert!(
            spread(&ys) < 1e-4,
            "flat under a generator turned {offset}: {ys:?}"
        );
        let xs: Vec<f32> = seg.positions.iter().map(|p| p[0]).collect();
        assert!(spread(&xs) > 0.5, "a quad, not a line: {xs:?}");
        // Its image unmirrored seen from above: u then v turn about +Y.
        for q in seg.positions.chunks(4) {
            let p: Vec<Vec3> = q.iter().map(|a| Vec3::from_array(*a)).collect();
            assert!(
                (p[1] - p[0]).cross(p[3] - p[0]).y > 0.0,
                "unmirrored from above under a generator turned {offset}: {q:?}"
            );
        }
    }
    // The emitter itself stood up a quarter turn about X: the quad stands too.
    let g = generator(Kind::Sprite(sprite));
    let mut s = GeneratorState::default();
    run(&mut s, &g, true, 5, 0.01);
    let tilted = Frame {
        turn: quarter,
        ..STILL
    };
    let seg = segment(&s, &g, tilted, view, Vec3::ZERO, 0).unwrap();
    assert!(
        seg.positions.iter().all(|p| p[2].abs() < 1e-4),
        "upright across the tilted emitter's up: {:?}",
        seg.positions
    );
}

#[test]
fn a_ribbon_follows_its_emitter_tapering_to_its_tail() {
    let ribbon = Ribbon {
        taper: 1,
        segments: 4,
        scroll_uv_percent: 0.0,
        scale_uv_percent: 100.0,
        width: 1.0,
        head_colour: [255, 102, 0, 255],
        tail_colour: [255, 157, 0, 45],
        granularity: 100.0,
    };
    let g = generator(Kind::Ribbon(ribbon));
    let mut s = GeneratorState::default();
    let mut rng = Cosmetic::new(3);
    for k in 0..10 {
        let at = Frame {
            at: Vec3::new(k as f32, 0.0, 0.0),
            ..STILL
        };
        s.step(&g, at, true, 1.0 / 60.0, &mut rng);
    }
    // Its four segments' places, the head where the emitter is.
    assert_eq!(s.points.len(), 5);
    assert_eq!(s.points[0].at, Vec3::new(9.0, 0.0, 0.0));
    let view = View {
        right: Vec3::X,
        up: Vec3::Y,
        eye: Vec3::new(5.0, 0.0, 10.0),
    };
    let seg = segment(&s, &g, STILL, view, Vec3::ZERO, 0).unwrap();
    assert_eq!(seg.positions.len(), 4 * 4);
    // The head half a width either side, the tail a point; its colour
    // halved for the shader's doubling, its alpha as stored.
    let mut head: Vec<f32> = seg.positions[1..3].iter().map(|p| p[1]).collect();
    head.sort_by(f32::total_cmp);
    assert_eq!(head, [-0.5, 0.5]);
    let tail = &seg.positions[seg.positions.len() - 4];
    assert!(tail[1].abs() < 1e-5);
    assert_eq!(seg.colors.as_ref().unwrap()[1], [128, 51, 0, 255]);
    // Its texture's v along it head to tail, u across (openspec AS.720):
    // the first quad's head corners at v 0, its tail's at a quarter, u 0 and
    // 1 across.
    let uv = &seg.uvs[0][..4];
    assert_eq!(uv[1][1], 0.0, "{uv:?}");
    assert_eq!(uv[0][1], 0.25, "{uv:?}");
    let mut across: Vec<f32> = uv.iter().map(|t| t[0]).collect();
    across.sort_by(f32::total_cmp);
    assert_eq!(across, [0.0, 0.0, 1.0, 1.0], "{uv:?}");
    // Taken off, its places age out and it's gone.
    for _ in 0..20 {
        s.step(&g, STILL, false, 1.0 / 60.0, &mut rng);
    }
    assert!(!s.live());
}

/// openspec AS.700, AS.720: a lightning's and a ribbon's material repeats
/// its texture along its length, the scale and scroll they carry needing
/// it; a sprite's keeps the sampler as stored.
#[test]
fn a_lightnings_texture_repeats_along_it() {
    let bolt = Lightning {
        taper: 0,
        segments: 1,
        scroll_uv_percent: 300.0,
        scale_uv_percent: 700.0,
        width: 1.1,
        colour: [170, 32, 255, 255],
        chaos_percent: 5.0,
        chaos_constrained: true,
        freeze: false,
    };
    let wraps = |kind: Kind| {
        let m = material("e", 0, &generator(kind)).unwrap();
        (m.textures[0].sampler.wrap_u, m.textures[0].sampler.wrap_v)
    };
    assert_eq!(wraps(Kind::Lightning(bolt)), (Wrap::Clamp, Wrap::Repeat));
    assert_eq!(wraps(Kind::Sprite(stream())), (Wrap::Clamp, Wrap::Clamp));
    let ribbon = Ribbon {
        taper: 0,
        segments: 4,
        scroll_uv_percent: 50.0,
        scale_uv_percent: 200.0,
        width: 1.0,
        head_colour: [255; 4],
        tail_colour: [255; 4],
        granularity: 100.0,
    };
    assert_eq!(wraps(Kind::Ribbon(ribbon)), (Wrap::Clamp, Wrap::Repeat));
}

/// openspec AS.700: a lightning lays its pieces from its generator to the
/// target its clone's scripts set, its middle points strayed within its
/// chaos and drawn anew each frame (held where it freezes), the width the
/// scripts set or else its own; no target, or off, it draws nothing.
#[test]
fn a_lightning_runs_from_its_generator_to_its_target() {
    let bolt = Lightning {
        taper: 0,
        segments: 4,
        scroll_uv_percent: 0.0,
        scale_uv_percent: 100.0,
        width: 0.5,
        colour: [255, 128, 64, 255],
        chaos_percent: 20.0,
        chaos_constrained: false,
        freeze: false,
    };
    let g = generator(Kind::Lightning(bolt));
    let mut s = GeneratorState::default();
    let mut rng = Cosmetic::new(7);
    s.step(&g, STILL, true, 1.0 / 60.0, &mut rng);
    assert!(s.points.is_empty() && !s.live(), "no target, nothing");
    let to = Vec3::new(8.0, 0.0, 0.0);
    s.target = Some(to);
    s.step(&g, STILL, true, 1.0 / 60.0, &mut rng);
    assert_eq!(s.points.len(), 5);
    assert_eq!((s.points[0].at, s.points[4].at), (Vec3::ZERO, to));
    // Each middle point within a fifth of a two-metre piece of the line.
    for (k, p) in s.points.iter().enumerate().take(4).skip(1) {
        let on_line = Vec3::new(2.0 * k as f32, 0.0, 0.0);
        let off = p.at.distance(on_line);
        assert!(off <= 0.4 + 1e-5, "point {k} {off} m off");
    }
    let first: Vec<Vec3> = s.points.iter().map(|p| p.at).collect();
    s.step(&g, STILL, true, 1.0 / 60.0, &mut rng);
    let second: Vec<Vec3> = s.points.iter().map(|p| p.at).collect();
    assert_ne!(first, second, "drawn anew each frame");
    let view = View {
        right: Vec3::X,
        up: Vec3::Y,
        eye: Vec3::new(4.0, 0.0, 10.0),
    };
    let seg = segment(&s, &g, STILL, view, Vec3::ZERO, 0).unwrap();
    assert_eq!(seg.positions.len(), 4 * 4);
    // Its texture's v runs along it and its u across (AS.700's review: the
    // disc's bolt textures stand tall): the first piece's two corners at its
    // start read v 0, the two at its end a quarter (100 % over 4 pieces),
    // and each end's two corners u 0 and 1.
    let uvs = &seg.uvs[0];
    let mut ends: Vec<(bool, [f32; 2])> = (0..4)
        .map(|k| (Vec3::from_array(seg.positions[k]).length() < 0.3, uvs[k]))
        .collect();
    ends.sort_by(|a, b| b.0.cmp(&a.0).then(a.1[0].total_cmp(&b.1[0])));
    assert_eq!(
        ends.iter().map(|e| e.1).collect::<Vec<_>>(),
        [[0.0, 0.0], [1.0, 0.0], [0.0, 0.25], [1.0, 0.25]],
        "{ends:?}"
    );
    // Its own width, then the scripts'; its colour as stored, a sprite's
    // 0x7F full strength (openspec AS.1223), its alpha as stored.
    let across = |seg: &guac_ir::model::Segment| {
        Vec3::from_array(seg.positions[0]).distance(Vec3::from_array(seg.positions[3]))
    };
    assert!((across(&seg) - 0.5).abs() < 1e-4, "{}", across(&seg));
    assert_eq!(seg.colors.as_ref().unwrap()[0], [255, 128, 64, 255]);
    s.width = Some(1.5);
    let seg = segment(&s, &g, STILL, view, Vec3::ZERO, 0).unwrap();
    assert!((across(&seg) - 1.5).abs() < 1e-4, "{}", across(&seg));
    // A tint its scripts wrote stands for the file's (openspec AS.1125):
    // `UI - Particle Remover` writes it to nothing as it lets one go.
    s.tint = Some([0; 4]);
    let seg = segment(&s, &g, STILL, view, Vec3::ZERO, 0).unwrap();
    assert!(
        seg.colors.as_ref().unwrap().iter().all(|c| *c == [0; 4]),
        "{:?}",
        seg.colors
    );
    s.tint = None;
    // Frozen, it holds what it drew while its ends hold.
    let frozen = generator(Kind::Lightning(Lightning {
        freeze: true,
        ..bolt
    }));
    let mut f = GeneratorState {
        target: Some(to),
        ..GeneratorState::default()
    };
    f.step(&frozen, STILL, true, 1.0 / 60.0, &mut rng);
    let held: Vec<Vec3> = f.points.iter().map(|p| p.at).collect();
    f.step(&frozen, STILL, true, 1.0 / 60.0, &mut rng);
    assert_eq!(held, f.points.iter().map(|p| p.at).collect::<Vec<_>>());
    // Off, gone at once.
    s.step(&g, STILL, false, 1.0 / 60.0, &mut rng);
    assert!(!s.live());
}

/// openspec AS.1223: Cynder's breath lets each set go by taking its end
/// off, freezing it and fading its tint's alpha out over 0.05 s; a frozen
/// strip whose end goes keeps the shape it last drew while its clone's in
/// play, and fades by the alpha written. Unfrozen, or once off, nothing.
#[test]
fn a_frozen_lightning_whose_end_goes_keeps_its_last_shape_until_taken_off() {
    let bolt = Lightning {
        taper: 2,
        segments: 15,
        scroll_uv_percent: 0.0,
        scale_uv_percent: 50.0,
        width: 0.25,
        colour: [255, 129, 255, 255],
        chaos_percent: 40.0,
        chaos_constrained: false,
        freeze: false,
    };
    let g = generator(Kind::Lightning(bolt));
    let mut rng = Cosmetic::new(3);
    let to = Vec3::new(6.0, 0.0, 0.0);
    let lit = |freeze: Option<bool>, rng: &mut Cosmetic| {
        let mut s = GeneratorState {
            target: Some(to),
            freeze,
            ..GeneratorState::default()
        };
        s.step(&g, STILL, true, 1.0 / 60.0, rng);
        assert_eq!(s.points.len(), 16);
        s
    };
    // The file's freeze is off: its end taken off, nothing.
    let mut s = lit(None, &mut rng);
    s.target = None;
    s.step(&g, STILL, true, 1.0 / 60.0, &mut rng);
    assert!(!s.live(), "unfrozen, its end gone, nothing");
    // Its scripts froze it: the last shape held, step after step.
    let mut s = lit(Some(true), &mut rng);
    let shape: Vec<Vec3> = s.points.iter().map(|p| p.at).collect();
    s.target = None;
    for _ in 0..3 {
        s.step(&g, STILL, true, 1.0 / 60.0, &mut rng);
        assert_eq!(shape, s.points.iter().map(|p| p.at).collect::<Vec<_>>());
    }
    let view = View {
        right: Vec3::X,
        up: Vec3::Y,
        eye: Vec3::new(3.0, 0.0, 10.0),
    };
    // Drawn at the alpha its fade wrote.
    s.tint = Some([255, 129, 255, 96]);
    let seg = segment(&s, &g, STILL, view, Vec3::ZERO, 0).expect("drawn");
    assert_eq!(seg.positions.len(), 15 * 4);
    assert!(
        seg.colors
            .as_ref()
            .unwrap()
            .iter()
            .all(|c| *c == [255, 129, 255, 96])
    );
    // Taken off, gone.
    s.step(&g, STILL, false, 1.0 / 60.0, &mut rng);
    assert!(!s.live(), "off, nothing");
    // Frozen but never drawn: nothing to hold.
    let mut s = GeneratorState {
        freeze: Some(true),
        ..GeneratorState::default()
    };
    s.step(&g, STILL, true, 1.0 / 60.0, &mut rng);
    assert!(!s.live());
}

/// openspec AS.1223: a lightning lays the pieces its clone's scripts wrote
/// (Cynder's breath: a strip's length over her range, times 15), else its
/// file's.
#[test]
fn a_lightning_lays_the_pieces_its_scripts_wrote() {
    let bolt = Lightning {
        taper: 0,
        segments: 15,
        scroll_uv_percent: 0.0,
        scale_uv_percent: 100.0,
        width: 0.25,
        colour: [255; 4],
        chaos_percent: 40.0,
        chaos_constrained: false,
        freeze: false,
    };
    let g = generator(Kind::Lightning(bolt));
    let mut rng = Cosmetic::new(5);
    let mut s = GeneratorState {
        target: Some(Vec3::new(4.0, 0.0, 0.0)),
        ..GeneratorState::default()
    };
    s.step(&g, STILL, true, 1.0 / 60.0, &mut rng);
    assert_eq!(s.points.len(), 16, "its file's 15");
    s.segments = Some(4);
    s.step(&g, STILL, true, 1.0 / 60.0, &mut rng);
    assert_eq!(s.points.len(), 5, "the scripts' 4");
    // Each middle point strays up to 40 % of its one-metre piece.
    assert!(
        s.points
            .iter()
            .enumerate()
            .all(|(k, p)| p.at.distance(Vec3::new(k as f32, 0.0, 0.0)) <= 0.4 + 1e-5)
    );
    s.segments = Some(0);
    s.step(&g, STILL, true, 1.0 / 60.0, &mut rng);
    assert_eq!(s.points.len(), 2, "none written as one");
}

#[test]
fn the_particles_draw_their_own_numbers_and_never_the_sessions() {
    let mut session = guac_script::Generator::seeded(5150);
    let before = session.clone();
    let mut sprite = stream();
    sprite.volume_size = [1.0; 3];
    sprite.spread = 1.0;
    sprite.speed_random = 1.0;
    let g = generator(Kind::Sprite(sprite));
    let mut a = GeneratorState::default();
    let mut rng = Cosmetic::new(42);
    for _ in 0..60 {
        a.step(&g, STILL, true, 1.0 / 60.0, &mut rng);
        // The scripts roll as they would with no particles at all.
        session.next_u32();
    }
    let mut alone = before.clone();
    for _ in 0..60 {
        alone.next_u32();
    }
    assert!(session == alone, "the session's draws are its own");
    assert_ne!(rng, Cosmetic::new(42), "the particles drew theirs");
    // Their numbers are the cosmetic generator's: the same seed gives the
    // same particles, another seed others.
    let mut b = GeneratorState::default();
    let mut again = Cosmetic::new(42);
    for _ in 0..60 {
        b.step(&g, STILL, true, 1.0 / 60.0, &mut again);
    }
    assert_eq!(a, b);
    let mut c = GeneratorState::default();
    let mut other = Cosmetic::new(43);
    for _ in 0..60 {
        c.step(&g, STILL, true, 1.0 / 60.0, &mut other);
    }
    assert_ne!(a.particles, c.particles);
}

#[test]
fn the_cosmetic_generator_spreads_its_units_over_zero_to_one() {
    let mut rng = Cosmetic::new(9);
    let draws: Vec<f32> = (0..10_000).map(|_| rng.unit()).collect();
    assert!(draws.iter().all(|u| (0.0..1.0).contains(u)));
    let mean = draws.iter().sum::<f32>() / draws.len() as f32;
    assert!((mean - 0.5).abs() < 0.02, "{mean}");
}

fn level_like_scene() -> guac_ir::shading::Scene {
    let lights = LevelLights {
        directional: [DirectionalLight::OFF; 3],
        points: Vec::new(),
        left_out: Vec::new(),
    };
    view_scene(&lights, &LevelFog::NONE, Mat4::IDENTITY)
}

#[test]
fn a_generator_draws_unlit_by_its_blend_and_glows_by_its_alpha_with_a_bloom() {
    let scene = level_like_scene();
    assert!(
        scene.fog && scene.point_lights.len() == 3,
        "a level's scene"
    );
    let mut g = generator(Kind::Sprite(stream()));
    let m = material("009_LavaBall_Trail", 1, &g).unwrap();
    assert_eq!(m.name, "particle 009_LavaBall_Trail#1");
    assert_eq!(m.states.blend, model::Blend::Additive);
    assert!(!m.states.depth_write && !m.states.two_sided);
    assert_eq!(m.params.glow, Glow::None);
    let c = CharacterMaterial::from_ir(&m, &scene, |_| Default::default()).unwrap();
    // The level's fog and point lights owned off: texture times colour.
    assert_eq!(
        (c.key.shader.pixel(), c.key.shader.vertex()),
        (0x0000, 0x1000)
    );
    g.blend = Blend::Blend;
    g.bloom = 5.0;
    let m = material("x", 0, &g).unwrap();
    assert_eq!(m.states.blend, model::Blend::Alpha);
    assert_eq!(m.params.glow, Glow::LayerAlpha);
    g.blend = Blend::Knockout;
    let m = material("x", 0, &g).unwrap();
    assert_eq!(
        (m.states.blend, m.states.alpha_test),
        (model::Blend::Alpha, Some(0.5))
    );
    g.texture = None;
    assert!(material("x", 0, &g).is_none(), "untextured draws nothing");
}

#[test]
fn the_emitters_draw_one_material_a_textured_generator_keyed_on_their_shape() {
    let mut glowing = generator(Kind::Sprite(stream()));
    glowing.bloom = 10.0;
    let mut bare = generator(Kind::Sprite(stream()));
    bare.texture = None;
    let emitter = |name: &str, gs: Vec<Generator>| guac_ir::particle::Emitter {
        name: name.into(),
        object: 1,
        generators: gs,
        unread: Vec::new(),
    };
    let archive = |es| Emitters {
        identity: guac_ir::DumpIdentity {
            title_id: "BLUS30968".into(),
            app_ver: "01.00".into(),
            manifest_hash: guac_ir::Sha256([0; 32]),
        },
        archive: "a".into(),
        emitters: es,
        refused: Vec::new(),
    };
    let parts = [
        archive(vec![emitter(
            "Trail",
            vec![glowing.clone(), bare, generator(Kind::Sprite(stream()))],
        )]),
        archive(vec![
            emitter("Trail", vec![glowing]),
            emitter("Steam", vec![]),
        ]),
    ];
    let (d, index) = drawn(&parts);
    assert_eq!(
        index,
        vec![
            (
                "Trail".to_owned(),
                vec![(0, Some(0)), (1, None), (2, Some(1))]
            ),
            ("Steam".to_owned(), vec![])
        ]
    );
    assert_eq!((d.materials.len(), d.segments.len()), (2, 2));
    let keys = crate::level_scene::keys(&d, &level_like_scene()).unwrap();
    // One colour key for both, and the glowing one's mask.
    assert_eq!(keys.len(), 2);
    let k = keys[0].0;
    assert_eq!(
        (
            k.mesh.uv_sets,
            k.mesh.tangents,
            k.mesh.colours,
            k.mesh.skinned
        ),
        (1, true, true, false)
    );
    assert_eq!(keys[1].0.material.pass, crate::character::Pass::LevelGlow);
}

/// A level's own emitter (AS.17) of `generators` at `at` in activity state
/// `state`, a range and a buffer in feet.
fn placed(name: &str, generators: Vec<Generator>, state: u32, range: f32, buffer: f32) -> Placed {
    Placed {
        emitter: guac_ir::particle::Emitter {
            name: name.into(),
            object: 1,
            generators,
            unread: Vec::new(),
        },
        position: [1.0, 2.0, 3.0],
        rotation: [0.0, 90.0, 0.0],
        scale: [200.0; 3],
        activity_state: state,
        activation_range: range,
        activation_range_buffer: buffer,
    }
}

/// AS.17: a level's own emitters draw off one material for each way
/// generators draw (texture and sampler, blend, glow), each generator
/// indexed in its emitter's order, an untextured one drawing nothing.
#[test]
fn a_levels_emitters_share_a_material_where_their_generators_draw_alike() {
    let added = generator(Kind::Sprite(stream()));
    let mut blended = added.clone();
    blended.blend = Blend::Blend;
    let mut glowing = added.clone();
    glowing.bloom = 5.0;
    let mut other = added.clone();
    other.texture.as_mut().unwrap().texture = "textures/y.ktx2".into();
    let mut bare = added.clone();
    bare.texture = None;
    let level = LevelEmitters {
        identity: guac_ir::DumpIdentity {
            title_id: "BLUS30968".into(),
            app_ver: "01.00".into(),
            manifest_hash: guac_ir::Sha256([0; 32]),
        },
        level: "level_213_tutotial".into(),
        emitters: vec![
            placed(
                "Dust",
                vec![added.clone(), blended.clone(), bare],
                4,
                70.0,
                0.0,
            ),
            placed("Dust(1)", vec![added, glowing], 4, 70.0, 0.0),
            placed("Splash", vec![other, blended], 5, 0.0, 0.0),
        ],
        refused: Vec::new(),
    };
    let (d, index) = drawn_placed(&level);
    assert_eq!(
        index,
        vec![
            vec![Some(0), Some(1), None],
            vec![Some(0), Some(2)],
            vec![Some(3), Some(1)],
        ]
    );
    assert_eq!((d.materials.len(), d.segments.len()), (4, 4));
    assert_eq!(d.materials[2].params.glow, Glow::LayerAlpha);
    assert_eq!(d.materials[3].textures[0].texture, "textures/y.ktx2");
    // Each segment the shape keying its own material.
    for (i, s) in d.segments.iter().enumerate() {
        assert_eq!(usize::from(s.material), i);
    }
}

/// AS.17: AG.7's rule on a level's own emitter, the hero's distance in
/// feet: a ranged UNMANAGED one stands within its range (at it too) and,
/// having stood, out to its range and buffer; one with no range stands
/// always without a buffer and never with one (its scripts'); a template
/// never; and where it stands is its place, turn and scale.
#[test]
fn a_levels_emitter_stands_by_ag7s_rule_where_its_file_places_it() {
    let g = vec![generator(Kind::Sprite(stream()))];
    let ranged = placed("Dust", g.clone(), 4, 70.0, 10.0);
    assert!(placed_stands(&ranged, false, Some(69.0)));
    assert!(placed_stands(&ranged, false, Some(70.0)));
    assert!(!placed_stands(&ranged, false, Some(75.0)));
    assert!(placed_stands(&ranged, true, Some(75.0)), "its buffer");
    assert!(!placed_stands(&ranged, true, Some(81.0)));
    assert!(!placed_stands(&ranged, false, None), "no hero");
    assert!(placed_stands(
        &placed("Mist", g.clone(), 4, 0.0, 0.0),
        false,
        None
    ));
    assert!(!placed_stands(
        &placed("Pick", g.clone(), 4, 0.0, 1.0),
        false,
        Some(0.0)
    ));
    assert!(!placed_stands(
        &placed("Puff", g.clone(), 5, 70.0, 0.0),
        false,
        Some(0.0)
    ));
    assert!(!placed_stands(
        &placed("Odd", g, 1, 70.0, 0.0),
        false,
        Some(0.0)
    ));
    let f = placed_frame(&ranged);
    assert_eq!(f.at, Vec3::new(1.0, 2.0, 3.0));
    assert_eq!(f.scale, 2.0);
    // A heading of 90 faces +x (AF.9's convention).
    assert!(
        (f.turn * Vec3::Z).distance(Vec3::X) < 1e-6,
        "{}",
        f.turn * Vec3::Z
    );
}
