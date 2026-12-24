//! Per-figure `.sky` stats endpoint. Feature-gated behind `sky-stats` so
//! release builds can opt out while the parser's decrypt path matures.
//!
//! Reads the file placing the figure would use
//! ([`working_copies::copy_path`]); 404 for a figure this profile has no file
//! for yet.

use std::sync::Arc;

use axum::extract::{Path as AxumPath, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use chrono::NaiveDateTime;
use serde::Serialize;
use skylander_core::FigureId;
use skylander_sky_parser::{
    FigureKind, HatId, SkyFigureStats, SkyGeneration, VariantInfo, XpSlots, parse,
};
use tracing::{debug, warn};

use crate::state::AppState;
use crate::working_copies;

/// Public JSON shape — same as [`SkyFigureStats`] minus `raw_blocks`, which
/// exists for debug tooling only and would bloat every response with 1 KiB of
/// bytes the phone can't use.
#[derive(Debug, Serialize)]
pub struct PublicSkyStats {
    pub figure_id: u32,
    pub variant: u16,
    pub variant_decoded: VariantInfo,
    pub serial: u32,
    pub trading_card_id: u64,
    pub web_code: String,
    pub error_byte: u8,
    pub figure_kind: FigureKind,
    pub source_game_gen: SkyGeneration,

    pub level: u8,
    pub xp_2011: u32,
    pub xp_2012: u16,
    pub xp_2013: u32,
    pub gold: u16,
    pub playtime_secs: u32,
    pub nickname: String,
    pub hero_points: u16,
    pub hat_current: HatId,
    pub hat_history: [HatId; 4],
    pub trinket: u8,
    pub last_placed: Option<NaiveDateTime>,
    pub last_reset: Option<NaiveDateTime>,
    pub heroic_challenges_ssa: u32,
    pub heroic_challenges_sg: u32,
    pub battlegrounds_flags: u32,
    pub quests_giants: u128,
    pub quests_swap_force: u128,
    pub checksums_valid: bool,
}

impl PublicSkyStats {
    /// `slots` is the figure's, from the list: the rule STATS wrote by.
    fn new(s: SkyFigureStats, slots: XpSlots) -> Self {
        let level = s.level(slots);
        Self {
            figure_id: s.figure_id.get(),
            variant: s.variant.get(),
            variant_decoded: s.variant_decoded,
            serial: s.serial,
            trading_card_id: s.trading_card_id,
            web_code: s.web_code,
            error_byte: s.error_byte,
            figure_kind: s.figure_kind,
            source_game_gen: s.source_game_gen,
            level,
            xp_2011: s.xp_2011,
            xp_2012: s.xp_2012,
            xp_2013: s.xp_2013,
            gold: s.gold,
            playtime_secs: s.playtime_secs,
            nickname: s.nickname,
            hero_points: s.hero_points,
            hat_current: s.hat_current,
            hat_history: s.hat_history,
            trinket: s.trinket,
            last_placed: s.last_placed,
            last_reset: s.last_reset,
            heroic_challenges_ssa: s.heroic_challenges_ssa,
            heroic_challenges_sg: s.heroic_challenges_sg,
            battlegrounds_flags: s.battlegrounds_flags,
            quests_giants: s.quests_giants,
            quests_swap_force: s.quests_swap_force,
            checksums_valid: s.checksums_valid,
        }
    }
}

/// Whether an id from the URL can be a file or folder name: untrusted ids must
/// never escape the `working/` root.
fn is_plain(id: &str) -> bool {
    !id.is_empty() && !id.contains(['/', '\\', '.'])
}

/// GET /api/profiles/:profile_id/figures/:figure_id/stats
pub async fn get_figure_stats(
    State(state): State<Arc<AppState>>,
    AxumPath((profile_id, figure_id)): AxumPath<(String, String)>,
) -> Response {
    if !is_plain(&profile_id) || !is_plain(&figure_id) {
        warn!(%profile_id, %figure_id, "rejecting stats lookup: illegal characters");
        return (StatusCode::BAD_REQUEST, "id contains illegal characters").into_response();
    }
    let Some(figure) = state.lookup_figure(&FigureId(figure_id)) else {
        return (StatusCode::NOT_FOUND, "figure not in catalog").into_response();
    };
    // The file placing and STATS' edit use.
    let path = match working_copies::copy_path(&state.library, &profile_id, figure) {
        Ok(p) => p,
        Err(e) => return crate::http::no_copy(e.into()),
    };

    debug!(path = %path.display(), "reading working copy for stats");
    let bytes = match tokio::fs::read(&path).await {
        Ok(b) => b,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return (
                StatusCode::NOT_FOUND,
                "no working copy for that profile+figure",
            )
                .into_response();
        }
        Err(e) => {
            warn!(path = %path.display(), error = %e, "failed to read working copy");
            return (StatusCode::INTERNAL_SERVER_ERROR, "read failed").into_response();
        }
    };

    match parse(&bytes) {
        Ok(stats) => {
            let slots = XpSlots::of(figure.game, figure.category);
            axum::Json(PublicSkyStats::new(stats, slots)).into_response()
        }
        Err(e) => {
            warn!(path = %path.display(), error = %e, "sky parse failed");
            (StatusCode::UNPROCESSABLE_ENTITY, e.to_string()).into_response()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_plain_ids_name_a_file() {
        for id in ["", "../etc", "b/c", "a\\b", "a.b"] {
            assert!(!is_plain(id), "{id:?}");
        }
        assert!(is_plain("01JABCDEFG"));
        assert!(is_plain("00000e-0805"));
    }
}
