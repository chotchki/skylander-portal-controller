# Data Licensing

The files in this `data/` directory are **derivative of the Skylanders Fandom
wiki** (<https://skylanders.fandom.com>), scraped by `tools/wiki-scrape`.

## Text (`figures.json`, `figures.manual.json`)

Text content (names, soul-gem names, signature moves, alignment) is licensed
**CC BY-SA 3.0** per the Fandom wiki terms.

## Toy catalogue ([`catalogue.json`](catalogue.json))

Not from the wiki. Toy ids and variant words, with the names, games, elements
and categories a figure pack's folder layout gives them, written by
[`tools/catalogue`](../tools/catalogue/src/lib.rs). No figure data.

## Images (`images/**/*.png`)

Images are hero portraits of Skylanders figures. Skylanders characters,
names, and artwork are trademarks and copyright of **Activision Publishing,
Inc.**. This project is an unofficial fan tool; images are used in low
resolution for identification purposes under a fair-use / nominative-fair-use
theory. Users must own the corresponding physical figures and firmware
backups to use this app. No game assets are redistributed.

## Attribution

Wiki pages cited inline per-figure via `wiki_page` in `figures.json`. See the
app's About screen for user-facing attribution copy.

## Fonts (`phone/assets/fonts/**`)

Both self-hosted fonts are licensed under the **SIL Open Font License 1.1**:

- **Titan One** — Copyright (c) 2012 The Titan One Project Authors
  (<https://github.com/googlefonts/titan-one>). Single regular weight.
- **Fraunces** — Copyright (c) 2019–2022 The Fraunces Project Authors
  (<https://github.com/undercase/Fraunces>). Variable font, weights 400–600
  in roman + italic (latin subset only).

Full OFL text: <https://openfontlicense.org>. No modifications made.
