# skylander-disc-reader

Reads your own Skylanders disc dump, read-only: which disc it is, and its figure roster and portraits, written into a cache outside the tree. Nothing in the product calls it yet; the module table is in [`lib.rs`](src/lib.rs).

The cache root is `DISC_CACHE_DIR` (the environment, else [`.env.dev`](../../.env.dev.example) in the folder you run from), required, and refused inside any git working tree. Give it a folder of its own: a dump's cache written at another version is deleted and rebuilt, and 2.0's extract names its folders the same way.

```sh
skylander-disc-reader identify <dump-dir>   # <dump-dir> holds PS3_GAME
skylander-disc-reader roster <dump-dir>
```

## Trying it without a disc

[`examples/synthetic-dump.rs`](examples/synthetic-dump.rs) writes the dump the tests use, built in code (nothing in it comes off a disc), from [`tests/common/mod.rs`](tests/common/mod.rs):

```sh
d=$(mktemp -d)
cargo run -p skylander-disc-reader --example synthetic-dump -- "$d"
DISC_CACHE_DIR="$d/cache" cargo run -p skylander-disc-reader -- identify "$d/dump"
```

A synthetic dump isn't in the known table, so `identify` prints its title id, version and hash, then refuses it (exit 1) and writes the unknown-dump report beside the cache root.
