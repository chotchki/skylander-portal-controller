//! The synthetic dump the tests and `examples/synthetic-dump.rs` make, built in
//! code: a PARAM.SFO, the roster builder's four archives and a few files of
//! made-up bytes. Nothing in it comes off a disc.

use std::fs;
use std::path::{Path, PathBuf};

use skylander_disc_formats::roster::builder::{disc, sample};
use skylander_disc_formats::sfo::builder::SfoBuilder;

pub const MARKER: &str = "synthetic-content-not-for-reports";

/// `<tmp>/dump/PS3_GAME/{PARAM.SFO,USRDIR/...}` at `app_ver`.
pub fn make_dump(tmp: &Path, app_ver: &str) -> PathBuf {
    let dump = tmp.join("dump");
    let game = dump.join("PS3_GAME");
    let usr = game.join("USRDIR");
    for d in ["movies", "level/sub"] {
        fs::create_dir_all(usr.join(d)).unwrap();
    }
    fs::write(
        game.join("PARAM.SFO"),
        SfoBuilder::disc_game("BLUS30968", app_ver, "01.00").build(),
    )
    .unwrap();
    for (path, bytes) in disc(&sample()).archives() {
        let path = usr.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, bytes).unwrap();
    }
    fs::write(usr.join("EBOOT.BIN"), b"not really an executable").unwrap();
    fs::write(usr.join("movies/x.mov"), vec![7u8; 3000]).unwrap();
    fs::write(usr.join("level/sub/EBOOT.BIN"), b"nested, so hashed").unwrap();
    fs::write(usr.join("level/sub/note"), MARKER).unwrap();
    dump
}
