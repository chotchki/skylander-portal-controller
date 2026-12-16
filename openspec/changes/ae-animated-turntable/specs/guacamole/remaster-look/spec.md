# Spec Delta

## Purpose

guacamole draws characters in one look, a remaster: the original's own models, materials, textures and shading model (the character-shading capability), worked in linear light at high dynamic range, drawn as the original's own output under a knee and eased toward full past it, without the original's colours clipping to another hue. It offers no look closer to the original's.

## ADDED Requirements

### Requirement: One look, in linear light
guacamole's TV SHALL draw characters with the original's shading model worked in linear light at high dynamic range, SHALL draw a colour under the curve's knee as it is, the original's own output, and SHALL NOT let a colour change hue by running past full in one channel. guacamole SHALL offer no other look: no key, setting or start option switches to one.

#### Scenario: Eruptor on his card
- **WHEN** Eruptor is placed and his model turns on his card
- **THEN** he's drawn in the remaster, and nothing on the guacamole PC or the phone switches him to another look

### Requirement: The lava stays orange
Drawn under the light rig of the oracle's chapter-one frame, Eruptor's lava SHALL read orange, its chroma-weighted hue below 95° where the oracle's is about 107°, and fewer than 1% of his pixels SHALL have red and green both at full.

#### Scenario: Eruptor at the oracle's frame
- **WHEN** Eruptor is drawn at the camera, idle time and light rig of the oracle's chapter-one frame
- **THEN** his lava reads orange where the oracle's reads yellow, with fewer than 1% of his pixels at full red and green

### Requirement: The disc's colours are decoded
Every colour the disc stores encoded for display SHALL be decoded into linear light before it's used: the colour, spec and rim textures plus the light, fog and replace colours. A lit part's lights SHALL be summed as stored and twice the sum taken into linear light before it multiplies the colour, as the original's stored sum multiplies its stored colour. Normal maps, tints and plain numbers SHALL be used as stored; twice the vertex colour SHALL go into linear light after the doubling.

#### Scenario: The key light
- **WHEN** a light's diffuse colour is stored as (172, 134, 18)
- **THEN** its specular and an unlit part's relief light with its linear value, about (0.41, 0.24, 0.006), not with 172/255, 134/255 and 18/255

#### Scenario: A lit part facing the key light
- **WHEN** a part of a stored grey of a half, at neutral tints, faces the start zone's key light (ambient stored as (39, 42, 67), diffuse as (172, 134, 18))
- **THEN** it draws about (0.65, 0.43, 0.09) in linear light, the decoded grey times twice the stored sum raised to 2.2, not about (0.19, 0.11, 0.03) from summing the decoded lights

#### Scenario: A vertex colour
- **WHEN** a part's vertex colour is stored as a quarter grey
- **THEN** it scales the decoded colour by 0.5 raised to 2.2, about 0.22, not by 0.5, and half grey scales it by 1

#### Scenario: A neutral tint
- **WHEN** a part with neutral tints is drawn
- **THEN** its tints scale it by 1.0079
