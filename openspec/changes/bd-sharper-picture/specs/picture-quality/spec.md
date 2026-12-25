# Spec Delta

## Purpose

The size the game's 3D scene is drawn at on the TV, how the launcher picks that size for the machine it runs on, and what it never writes to get there. The game's own code draws every frame; the launcher only tells the emulator how many real pixels stand behind the game's render targets, how its textures are filtered at a slant and how large a surface to present to.

## ADDED Requirements

### Requirement: The scene is drawn at the display's size where the machine holds it

With the picture setting on, the launcher SHALL start the game so that its 3D scene is drawn at least as tall as the display, in whole steps of the game's own size, up to the largest step measured to hold the game's frame rate on that platform.

#### Scenario: A 4K TV on a machine that holds it

- **WHEN** the setting is on, the display is 2160 lines tall and the largest step measured for the platform is four
- **THEN** the game's scene is drawn 2160 lines tall, and a picture of a held frame taken before the output stretch is four times the size it is with the setting off

#### Scenario: A display smaller than the cap

- **WHEN** the setting is on and the display is 1080 lines tall
- **THEN** the scene is drawn 1080 lines tall and no larger

#### Scenario: A machine capped below its display

- **WHEN** the setting is on, the display is 2160 lines tall and the largest step measured for the platform is three
- **THEN** the scene is drawn at step three and stretched once to the display

### Requirement: Slanted surfaces are filtered at the highest anisotropy with the setting on

With the picture setting on, the launcher SHALL have the emulator filter the game's textures at 16x anisotropy in place of the 1x the game asks for.

#### Scenario: A floor seen at a low angle

- **WHEN** a held frame shows a floor running into the distance, taken once with the setting off and once on at the same scene size
- **THEN** the two pictures differ on the floor's far part and the second holds the texture's pattern further out

### Requirement: Off is exactly today's launch

With the picture setting off, the launcher SHALL start the emulator with no video value of its own, so that the user's RPCS3 settings decide the picture as they did before this change.

#### Scenario: The setting is off

- **WHEN** a game is launched with the setting off
- **THEN** the emulator's scene size and filtering are whatever the user's own RPCS3 config says, and a picture of a held frame is the size it was before this change

### Requirement: The launcher writes no video setting into the user's RPCS3 files

The launcher SHALL NOT create or change a file in the user's RPCS3 folder to apply the picture setting.

#### Scenario: A game is launched with the setting on

- **WHEN** a game is launched with the setting on and then quit
- **THEN** every file in the user's RPCS3 folder that held a video setting before the launch holds the same one after, and no per-game config file has appeared

### Requirement: On a Mac the game is presented at the display's size

On a Mac the launcher SHALL have the emulator present to a surface as large as the display's 16:9 area, so that a scene drawn larger than 720 lines is not shrunk before it reaches the screen.

#### Scenario: A 1440-line display

- **WHEN** the setting is on and the Mac's display is 2560x1440
- **THEN** the game's surface is 2560x1440 and the launcher shows it without enlarging it

#### Scenario: An emulator that isn't told a size

- **WHEN** the emulator is started with no surface size from the launcher
- **THEN** its surface is 1280x720, as before this change

### Requirement: The setting is the machine's own and a person can change it

The picture setting SHALL be kept per machine in the app's own config, shown on the TV's settings screen with which of the two (the launcher or the user's RPCS3 config) is deciding the picture, and applied at the next game launch.

#### Scenario: A family turns it off

- **WHEN** someone turns the setting off on the TV's settings screen and launches a game
- **THEN** that launch and every later one on that machine use the user's own RPCS3 settings, and the other machines' setting is untouched
