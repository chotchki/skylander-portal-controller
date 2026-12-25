//! Plays a [`SessionScript`] from its boot to the session's end (openspec AZ.7).
//! Figures go through the product's own `LOAD` and `CLEAR`; the harness has no
//! figure verb of its own.
//!
//! A step that fails ends the run through [`Session::end`] like a run that
//! passed, so the emulator is stopped and the real folders are compared either
//! way.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::time::Duration;

use anyhow::{Context, Result, anyhow, bail};
use skylander_core::SlotIndex;
use skylander_rpcs3_control::PortalDriver;

use crate::home::{HarnessHome, RealRpcs3};
use crate::paths::outside_checkout;
use crate::picture::{Picture, judge};
use crate::script::{Action, SessionScript};
use crate::session::{self, BootOptions, Ended, Session};

/// How long a step waits on an emulator that shows no movement.
pub const STEP: Duration = Duration::from_secs(120);

/// Boots as `opts` says (the script's `Boot` naming the savestate, if any, and
/// the video settings), plays the rest of the script and ends the session. `say` gets a line a step.
pub fn run(
    script: &SessionScript,
    home: &HarnessHome,
    real: &RealRpcs3,
    mut opts: BootOptions,
    say: &mut dyn FnMut(&str),
) -> Result<Ended> {
    let [
        Action::Boot {
            savestate,
            video,
            reconnect,
        },
        rest @ ..,
    ] = script.actions()
    else {
        bail!("the script doesn't start with a boot");
    };
    opts.savestate = savestate.clone();
    opts.video = video.clone();
    let cancel = opts.cancel;
    let mut session = session::boot(home, real, &opts)?;
    say(&session.identity().line());
    say(&format!(
        "booted; output in {}",
        session.out_dir().display()
    ));

    let mut shots = BTreeMap::new();
    let restored = match savestate {
        Some(_) if *reconnect => session
            .control()
            .restored(STEP)
            .map(|s| say(&format!("step 1: the state paused at frame {}", s.frames)))
            .context("step 1 failed"),
        Some(_) => session
            .control()
            .restored_pause(STEP)
            .map(|s| say(&format!("step 1: the state paused at frame {}", s.frames)))
            .context("step 1 failed"),
        None => Ok(()),
    };
    let played = restored.and_then(|()| {
        rest.iter().enumerate().try_for_each(|(n, action)| {
            if cancel.is_some_and(|c| c.load(Ordering::SeqCst)) {
                bail!("interrupted");
            }
            // Numbered from the script's first step, which is the boot.
            let number = n + 2;
            play(&mut session, number, action, &mut shots)
                .map(|said| say(&format!("step {number}: {said}")))
                .with_context(|| format!("step {number} failed"))
        })
    });
    match played {
        Ok(()) => session.end(),
        Err(mut error) => {
            if let Err(exited) = session.check_alive() {
                error = error.context(format!("{exited:#}"));
            }
            match session.end() {
                Ok(ended) => Err(error.context(format!(
                    "the session ended cleanly after it; {} real entries unchanged",
                    ended.real_entries
                ))),
                Err(end) => Err(anyhow!("{error:#}\nand ending the session failed: {end:#}")),
            }
        }
    }
}

fn play(
    session: &mut Session,
    number: usize,
    action: &Action,
    shots: &mut BTreeMap<String, PathBuf>,
) -> Result<String> {
    let out = session.out_dir().to_path_buf();
    let control = session.control();
    Ok(match action {
        Action::Boot { .. } => bail!("a script boots once"),
        Action::WaitFrame(frame) => {
            control.wait_rendering(STEP)?;
            control.pause_at(*frame, STEP)?;
            format!("paused at frame {frame}")
        }
        Action::Pads { path, script } => {
            let state = control.state()?;
            if state.status != "paused" {
                bail!("pads load at a pause, and STATE reads {}", state.status);
            }
            let base = state.frames + 1;
            let lines = control.load_pads(script, base)?;
            // The frame after the last step's: that one's reads have happened.
            let last = base
                .checked_add(script.last_offset())
                .and_then(|f| f.checked_add(1))
                .context("the pad script runs past the last frame")?;
            control.pause_at(last, STEP)?;
            format!(
                "{lines} pad entries from {} at frame {base}, run to frame {last}",
                path.display()
            )
        }
        Action::Load(figure) => {
            // The emulator writes to the file it loads, and the script's is the
            // caller's to keep. Written anew: a file copy would keep a read-only
            // source's mode, and the emulator couldn't open it.
            let name = figure.file_name().context("the figure has no file name")?;
            let copy =
                outside_checkout(&out.join(format!("load-{number}-{}", name.to_string_lossy())))?;
            std::fs::read(figure)
                .and_then(|bytes| std::fs::write(&copy, bytes))
                .with_context(|| format!("copying {}", figure.display()))?;
            control.driver().load(SlotIndex::new(0)?, &copy)?;
            format!("loaded a copy of {}", figure.display())
        }
        Action::Clear(slot) => {
            control.driver().clear(SlotIndex::new(*slot)?)?;
            format!("cleared slot {slot}")
        }
        Action::Screenshot(name) => {
            control.wait_rendering(STEP)?;
            let shot = control.screenshot(&out, STEP)?;
            let named = outside_checkout(&out.join(format!("{name}.png")))?;
            std::fs::copy(&shot.path, &named)
                .with_context(|| format!("copying {}", shot.path.display()))?;
            let said = format!("{} flip={}", named.display(), shot.flip);
            shots.insert(name.clone(), named);
            said
        }
        Action::Compare {
            shot,
            reference,
            bound,
            masks,
        } => {
            let path = shots
                .get(shot)
                .with_context(|| format!("no shot named {shot:?}"))?;
            let judged = judge(
                &Picture::load(reference)?,
                &Picture::load(path)?,
                masks,
                *bound,
            )
            .with_context(|| format!("shot {shot:?} against {}", reference.display()))?;
            format!(
                "shot {shot:?} matches {}: FLIP {:.5}, bound {bound}",
                reference.display(),
                judged.score
            )
        }
    })
}
