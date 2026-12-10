-- The hat a figure wears, per profile per figure (openspec AS.2106, design
-- decision 8): the scripts' own `pp_Hat` word, the hat's number and one. The
-- original keeps it on the toy; ours keeps it beside the figure's row, written
-- and dropped under the row's generation, and gone with the row (a reset, a
-- profile deleted). No row here is bare, so every figure a family already has
-- comes through bare.
--
-- A table of its own made only if it isn't there, so this migration runs
-- again harmlessly: a build from before it refuses a database that has run
-- it (sqlx knows no version past its own), and deleting this migration's row
-- in `_sqlx_migrations` lets that build start, with this table left alone and
-- whole when a newer build runs this again.

CREATE TABLE IF NOT EXISTS figure_hats (
    profile_id TEXT NOT NULL,
    figure_id  TEXT NOT NULL,
    hat        INTEGER NOT NULL,
    PRIMARY KEY (profile_id, figure_id),
    FOREIGN KEY (profile_id, figure_id)
        REFERENCES figure_instances(profile_id, figure_id) ON DELETE CASCADE
);
