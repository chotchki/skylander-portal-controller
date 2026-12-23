//! Screenshots judged against a reference (openspec AZ.7, design decision 7).
//! The emulator isn't deterministic, so a still scene is compared with FLIP, the
//! perceptual difference NVlabs publishes, against a bound a test records.
//! [`differing_pixels`] is the exact comparison, for a paused frame against a
//! second shot of itself. Knows no game.
//!
//! The `nv-flip` crate vendors the reference's C++ and builds it with `cc`. At
//! [`reference_pixels_per_degree`] its mean is the reference's (2.0 measured it
//! on the published example pair); the crate's `DEFAULT_PIXELS_PER_DEGREE` is
//! that value rounded to 67, which isn't the same number, so it isn't used.
//!
//! A [`Mask`] is a rectangle a comparison ignores (a clock, a sparkle). FLIP
//! filters over neighbouring pixels, so a masked area is painted with the
//! reference's pixels before the comparison, else it would leak into the pixels
//! around it. It is then left out of the mean too, so a large mask doesn't
//! dilute a small real difference.

use std::path::Path;

use anyhow::{Context, Result, bail};
use serde::Deserialize;

use crate::paths::outside_checkout;

/// An 8-bit sRGB image, row-major from the top-left. Alpha is dropped: a
/// screenshot's is 255 throughout.
#[derive(Clone, PartialEq, Eq)]
pub struct Picture {
    width: u32,
    height: u32,
    rgb: Vec<u8>,
}

impl std::fmt::Debug for Picture {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Picture({}x{})", self.width, self.height)
    }
}

/// The most pixels a side: FLIP's memory grows with the area.
const MAX_SIDE: u32 = 8192;

impl Picture {
    pub fn from_rgb8(width: u32, height: u32, rgb: Vec<u8>) -> Result<Self> {
        if width == 0 || height == 0 || width > MAX_SIDE || height > MAX_SIDE {
            bail!("a picture is 1 to {MAX_SIDE} pixels a side, not {width}x{height}");
        }
        let expected = width as usize * height as usize * 3;
        if rgb.len() != expected {
            bail!(
                "{width}x{height} takes {expected} bytes of RGB, not {}",
                rgb.len()
            );
        }
        Ok(Self { width, height, rgb })
    }

    /// Reads a PNG, refusing a path inside a git work tree: a picture of a game
    /// is game data and is neither kept in the tree nor read from it.
    pub fn load(path: &Path) -> Result<Self> {
        let path = outside_checkout(path)?;
        let image = image::open(&path)
            .with_context(|| format!("reading the picture {}", path.display()))?
            .into_rgb8();
        let (width, height) = image.dimensions();
        Self::from_rgb8(width, height, image.into_raw())
    }

    pub fn width(&self) -> u32 {
        self.width
    }

    pub fn height(&self) -> u32 {
        self.height
    }
}

/// A rectangle, in pixels from the top-left, that a comparison ignores.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Mask {
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
}

impl Mask {
    /// Refused when empty or past `picture`'s edge: most likely a typo, and a
    /// mask that quietly did nothing would hide it.
    fn check(&self, picture: &Picture) -> Result<()> {
        let fits = |at: u32, len: u32, side: u32| {
            len > 0 && at.checked_add(len).is_some_and(|end| end <= side)
        };
        if !fits(self.x, self.w, picture.width) || !fits(self.y, self.h, picture.height) {
            bail!(
                "mask {self:?} is empty or runs off a {}x{} picture",
                picture.width,
                picture.height
            );
        }
        Ok(())
    }
}

/// One flag a pixel, false under a mask. Fails when the masks leave none.
fn kept(masks: &[Mask], picture: &Picture) -> Result<Vec<bool>> {
    let width = picture.width as usize;
    let mut keep = vec![true; width * picture.height as usize];
    for mask in masks {
        mask.check(picture)?;
        for y in mask.y..mask.y + mask.h {
            let row = y as usize * width;
            keep[row + mask.x as usize..row + (mask.x + mask.w) as usize].fill(false);
        }
    }
    if !keep.iter().any(|&k| k) {
        bail!("the masks cover the whole picture, so there is nothing to compare");
    }
    Ok(keep)
}

fn same_size(reference: &Picture, test: &Picture) -> Result<()> {
    if (reference.width, reference.height) != (test.width, test.height) {
        bail!(
            "the pictures differ in size: the reference is {}x{}, the other {}x{}",
            reference.width,
            reference.height,
            test.width,
            test.height
        );
    }
    Ok(())
}

/// The reference's default viewing condition, 0.7 m from a 0.7 m wide monitor
/// 3,840 pixels across. FLIP's numbers compare only at one value.
pub fn reference_pixels_per_degree() -> f32 {
    nv_flip::pixels_per_degree(0.7, 3840.0, 0.7)
}

/// FLIP's mean error of `test` against `reference` over the unmasked pixels,
/// 0 (identical) to 1.
pub fn flip(reference: &Picture, test: &Picture, masks: &[Mask]) -> Result<f64> {
    same_size(reference, test)?;
    let keep = kept(masks, reference)?;
    let mut painted = test.rgb.clone();
    for (pixel, _) in keep.iter().enumerate().filter(|&(_, &k)| !k) {
        let at = pixel * 3..pixel * 3 + 3;
        painted[at.clone()].copy_from_slice(&reference.rgb[at]);
    }
    let (width, height) = (reference.width, reference.height);
    let r = nv_flip::FlipImageRgb8::with_data(width, height, &reference.rgb);
    let t = nv_flip::FlipImageRgb8::with_data(width, height, &painted);
    let values = nv_flip::flip(r, t, reference_pixels_per_degree()).to_vec();
    let (mut sum, mut count) = (0.0f64, 0u64);
    for (value, _) in values.iter().zip(&keep).filter(|&(_, &k)| k) {
        // A NaN mean would compare as within any bound.
        if !value.is_finite() {
            bail!("FLIP answered {value} for a pixel");
        }
        sum += f64::from(*value);
        count += 1;
    }
    Ok(sum / count as f64)
}

/// Counts unmasked pixels whose RGB isn't equal, with no tolerance.
pub fn differing_pixels(reference: &Picture, test: &Picture, masks: &[Mask]) -> Result<u64> {
    same_size(reference, test)?;
    let keep = kept(masks, reference)?;
    Ok(reference
        .rgb
        .as_chunks::<3>()
        .0
        .iter()
        .zip(test.rgb.as_chunks::<3>().0)
        .zip(keep)
        .filter(|((a, b), keep)| *keep && a != b)
        .count() as u64)
}

/// A FLIP score against the bound it has to stay at or under.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Judged {
    pub score: f64,
    pub bound: f64,
}

impl Judged {
    pub fn passed(&self) -> bool {
        self.score <= self.bound
    }
}

/// A bound is a FLIP mean, so it's a number from 0 to 1.
pub fn check_bound(bound: f64) -> Result<()> {
    if !(0.0..=1.0).contains(&bound) {
        bail!("a bound is a FLIP mean from 0 to 1, not {bound}");
    }
    Ok(())
}

/// [`flip`], then the verdict against `bound`; fails naming both when the score
/// is over it.
pub fn judge(reference: &Picture, test: &Picture, masks: &[Mask], bound: f64) -> Result<Judged> {
    check_bound(bound)?;
    let judged = Judged {
        score: flip(reference, test, masks)?,
        bound,
    };
    if !judged.passed() {
        bail!(
            "the pictures differ: FLIP {:.5} is over the bound {}",
            judged.score,
            judged.bound
        );
    }
    Ok(judged)
}

#[cfg(test)]
mod tests {
    use super::*;

    const W: u32 = 64;
    const H: u32 = 48;

    /// Gradients and stripes; `lift` brightens a 16x16 square at (8, 8).
    fn picture(lift: u8) -> Picture {
        let mut rgb = Vec::new();
        for y in 0..H {
            for x in 0..W {
                let lifted = (8..24).contains(&x) && (8..24).contains(&y);
                let stripe = if (x / 4 + y / 4) % 2 == 0 { 120 } else { 40 };
                for base in [(x * 3) as u8, (y * 4) as u8, stripe] {
                    rgb.push(if lifted {
                        base.saturating_add(lift)
                    } else {
                        base
                    });
                }
            }
        }
        Picture::from_rgb8(W, H, rgb).unwrap()
    }

    /// `picture(0)` with one corner pixel pure blue, too far from the lower half for
    /// FLIP's filters to reach it.
    fn top_left() -> Picture {
        let mut picture = picture(0);
        picture.rgb[..3].fill(0);
        picture.rgb[2] = 255;
        picture
    }

    const SQUARE: Mask = Mask {
        x: 8,
        y: 8,
        w: 16,
        h: 16,
    };

    #[test]
    fn identical_pictures_score_zero_and_differ_nowhere() {
        assert_eq!(flip(&picture(0), &picture(0), &[]).unwrap(), 0.0);
        assert_eq!(differing_pixels(&picture(0), &picture(0), &[]).unwrap(), 0);
    }

    /// The square lifted by 12 levels scored 0.02242 when the bound was
    /// recorded, and by 24 levels 0.03756.
    #[test]
    fn a_known_pair_is_inside_its_recorded_bound_and_outside_it_at_twice_the_difference() {
        const BOUND: f64 = 0.03;
        let near = flip(&picture(0), &picture(12), &[]).unwrap();
        let far = flip(&picture(0), &picture(24), &[]).unwrap();
        eprintln!("near {near:.5} far {far:.5} bound {BOUND}");
        assert!(near > 0.0 && near <= BOUND, "{near}");
        assert!(far > BOUND, "{far}");
        assert!(judge(&picture(0), &picture(12), &[], BOUND).is_ok());
        let error = judge(&picture(0), &picture(24), &[], BOUND)
            .unwrap_err()
            .to_string();
        assert!(error.contains(&format!("{far:.5}")), "{error}");
        assert!(error.contains("over the bound 0.03"), "{error}");
        // The bound is the most allowed, not the least.
        assert!(judge(&picture(0), &picture(12), &[], near).is_ok());
        assert!(judge(&picture(0), &picture(0), &[], 0.0).is_ok());
    }

    #[test]
    fn a_masked_difference_scores_zero_and_an_unmasked_one_does_not() {
        let (a, b) = (picture(0), picture(200));
        assert!(flip(&a, &b, &[]).unwrap() > 0.0);
        assert_eq!(flip(&a, &b, &[SQUARE]).unwrap(), 0.0);
        assert_eq!(differing_pixels(&a, &b, &[SQUARE]).unwrap(), 0);
        assert_eq!(differing_pixels(&a, &b, &[]).unwrap(), 256);
        // Half the square masked leaves the other half to count.
        let half = Mask { w: 8, ..SQUARE };
        assert!(flip(&a, &b, &[half]).unwrap() > 0.0);
        assert_eq!(differing_pixels(&a, &b, &[half]).unwrap(), 128);
        // A mask far from the difference takes its pixels out of the mean, so the
        // same error over half the picture scores twice as much.
        let far = Mask {
            x: 0,
            y: 24,
            w: W,
            h: 24,
        };
        let (a, b) = (picture(0), top_left());
        let whole = flip(&a, &b, &[]).unwrap();
        let masked = flip(&a, &b, &[far]).unwrap();
        assert!((masked / whole - 2.0).abs() < 1e-3, "{masked} {whole}");
    }

    #[test]
    fn mismatched_sizes_bad_masks_and_bad_bounds_are_refused() {
        let small = Picture::from_rgb8(4, 4, vec![9; 48]).unwrap();
        for err in [
            flip(&picture(0), &small, &[]).unwrap_err(),
            differing_pixels(&picture(0), &small, &[]).unwrap_err(),
        ] {
            assert!(err.to_string().contains("differ in size"), "{err}");
        }
        for mask in [
            Mask { w: 0, ..SQUARE },
            Mask {
                x: W - 1,
                w: 2,
                ..SQUARE
            },
            Mask {
                y: u32::MAX,
                ..SQUARE
            },
        ] {
            let err = flip(&picture(0), &picture(0), &[mask]).unwrap_err();
            assert!(err.to_string().contains("runs off"), "{err}");
        }
        let all = Mask {
            x: 0,
            y: 0,
            w: W,
            h: H,
        };
        let err = flip(&picture(0), &picture(0), &[all]).unwrap_err();
        assert!(err.to_string().contains("whole picture"), "{err}");
        for bound in [-0.1, 1.5, f64::NAN, f64::INFINITY] {
            assert!(
                judge(&picture(0), &picture(0), &[], bound).is_err(),
                "{bound}"
            );
        }
        assert!(Picture::from_rgb8(4, 4, vec![0; 47]).is_err());
        assert!(Picture::from_rgb8(0, 4, vec![]).is_err());
    }

    #[test]
    fn a_picture_loads_from_a_png_outside_a_work_tree_only() {
        let tmp = tempfile::tempdir().unwrap();
        let png = tmp.path().join("a.png");
        image::RgbImage::from_raw(W, H, picture(12).rgb.clone())
            .unwrap()
            .save(&png)
            .unwrap();
        assert_eq!(Picture::load(&png).unwrap(), picture(12));
        // A stand-in work tree holding a real picture, so only the check refuses.
        let tree = tmp.path().join("tree");
        std::fs::create_dir_all(tree.join(".git")).unwrap();
        std::fs::copy(&png, tree.join("a.png")).unwrap();
        let err = Picture::load(&tree.join("a.png")).unwrap_err().to_string();
        assert!(err.contains("git work tree"), "{err}");
    }
}
