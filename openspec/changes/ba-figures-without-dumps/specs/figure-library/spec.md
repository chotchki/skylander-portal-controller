# Spec Delta

## Purpose

Which figures the phone offers for a game, and where the file behind a figure comes from the first time a profile uses it.

## ADDED Requirements

### Requirement: The figure list needs no figure files

The phone SHALL list figures, each with its name, game, element and category, on an install that has no pack of figure files configured.

#### Scenario: A fresh install with no pack

- **WHEN** the app runs with no pack configured and a phone opens the collection
- **THEN** the phone lists the figures the running game can use, grouped and filtered as it is with a pack

#### Scenario: The same list with a pack

- **WHEN** a pack is configured that holds every figure the list names
- **THEN** the phone shows the same figures under the same ids as it does with no pack

### Requirement: A figure used for the first time gets a file of its own

The first time a profile places a figure the app SHALL give the emulator a file that belongs to that profile and that figure. With no pack that holds the figure, the file SHALL be a new figure of that toy and variant with no progress in it.

#### Scenario: First use with no pack

- **WHEN** a profile places a figure it has never placed, and no pack holds that figure
- **THEN** the figure appears on the portal and the game treats it as a new figure of that toy

#### Scenario: First use with a pack

- **WHEN** a profile places a figure it has never placed, and a configured pack holds that figure
- **THEN** the profile's file starts as a copy of the pack's file, and the pack's own file is never opened by the emulator

#### Scenario: Two new figures of one toy

- **WHEN** two profiles each place the same figure for the first time with no pack
- **THEN** each has its own file, and both can be on the portal at once

### Requirement: A figure in use keeps its data

A file a profile already has for a figure SHALL be used as it is, whatever it was first made from.

#### Scenario: An install from before this change

- **WHEN** a profile that placed a figure under an earlier version places it again
- **THEN** the game shows the level, gold and upgrades that figure had

#### Scenario: The pack is taken away

- **WHEN** a pack that was configured is removed and a profile places a figure it has used before
- **THEN** the figure loads from the profile's own file with its progress

### Requirement: A kind of figure a game has not been shown to accept is not made

The app SHALL make a new figure only for a kind of figure (a character, an item, a trap, a vehicle and so on) that a game has been measured to accept, and SHALL say why a figure of any other kind is unavailable when no pack holds it.

#### Scenario: A kind not yet measured, no pack

- **WHEN** a profile opens a figure of a kind not yet measured and no pack holds it
- **THEN** the phone shows the figure as unavailable with the reason, and offers no way to place it

#### Scenario: A kind not yet measured, with a pack

- **WHEN** a profile places a figure of a kind not yet measured and a configured pack holds it
- **THEN** the figure is placed from a copy of the pack's file

### Requirement: Setup asks for no figure files

First-launch setup SHALL complete without asking for a pack of figure files.

#### Scenario: First launch

- **WHEN** the app is set up for the first time
- **THEN** no step asks where figure files are, and setup finishes with the figure list available
