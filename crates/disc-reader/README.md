# skylander-disc-reader

Reads your own Skylanders disc dump, read-only: which disc it is, and its figure roster and portraits, written into a cache outside the tree. Nothing in the product calls it yet; the module table is in [`lib.rs`](src/lib.rs).

The cache root is `DISC_CACHE_DIR` (the environment, else [`.env.dev`](../../.env.dev.example) in the folder you run from), required, and refused inside any git working tree. Give it a folder of its own: a dump's cache written at another version is deleted and rebuilt, and 2.0's extract names its folders the same way.

```sh
skylander-disc-reader identify <dump-dir>   # <dump-dir> holds PS3_GAME
skylander-disc-reader roster <dump-dir>
```

## Testing against a real disc

Four `#[ignore]`d tests run the parsers and the reader on your own Giants dump (BLUS30968 01.00): three in [`tests/real_dump.rs`](tests/real_dump.rs) (the dump is the known one, the roster, the portraits) and one in the formats crate's [`real_textures.rs`](../disc-formats/tests/real_textures.rs) (every texture in the character archives decodes). CI and `cargo test --workspace` skip them.

| Key | What it names |
|---|---|
| `DISC_GIANTS_DUMP` | the folder holding `PS3_GAME`; only ever read |
| `DISC_CACHE_DIR` | the cache root, outside every git checkout; only the portraits test writes there |

The tests look each up in the environment, then in the workspace's `.env.dev` (the CLI reads the one in the folder it's run from). A test missing its key fails naming it.

```sh
cargo test -p skylander-disc-reader -p skylander-disc-formats -- --ignored --nocapture
```

The portraits test removes this dump's own folder under `DISC_CACHE_DIR` partway and builds it again (the path is printed first), so it leaves a complete cache behind.

## Trying it without a disc

[`examples/synthetic-dump.rs`](examples/synthetic-dump.rs) writes the dump the tests use, built in code (nothing in it comes off a disc), from [`tests/common/mod.rs`](tests/common/mod.rs):

```sh
d=$(mktemp -d)
cargo run -p skylander-disc-reader --example synthetic-dump -- "$d"
DISC_CACHE_DIR="$d/cache" cargo run -p skylander-disc-reader -- identify "$d/dump"
```

A synthetic dump isn't in the known table, so `identify` prints its title id, version and hash, then refuses it (exit 1) and writes the unknown-dump report beside the cache root.
