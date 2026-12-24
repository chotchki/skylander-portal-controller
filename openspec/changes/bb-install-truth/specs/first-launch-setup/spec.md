# Spec Delta

## Purpose

What first-launch setup asks a user for, what it checks before it lets them go on, what the app writes outside its own folder and what a user is told when setup or a launch can't work.

## ADDED Requirements

### Requirement: A Mac uses the emulator's one folder

On a Mac an install driving the real emulator SHALL use the one folder that emulator reads, whatever folder an earlier setup saved.

#### Scenario: A folder picked by an earlier version

- **WHEN** a Mac whose setup once saved another folder starts the app
- **THEN** the games listed and the settings the app writes are those of the emulator's own folder

### Requirement: Setup and the phone list the same games

Setup and the phone's game picker SHALL read the same list of installed games from the RPCS3 folder.

#### Scenario: An old list left beside a newer one

- **WHEN** a Windows RPCS3 folder holds an old games list at its root beside the one the emulator reads
- **THEN** setup and the phone list the games of the one the emulator reads

### Requirement: Demo mode stays demo

An install set up in demo mode SHALL run the in-memory portal at every launch until setup is run again, on Windows and on a Mac, and SHALL write nothing into the user's RPCS3 folder.

#### Scenario: Demo chosen on a Mac that bundles the emulator

- **WHEN** a user picks demo mode in setup on a Mac whose app bundles the emulator, then quits and starts the app again
- **THEN** both launches run the demo portal, no emulator starts and the user's RPCS3 config is unchanged

### Requirement: Setup asks only for what can differ

Setup SHALL NOT ask for a location the emulator can't be told to use. On a Mac it SHALL show the one folder the emulator reads and what was found there.

#### Scenario: Setup on a Mac

- **WHEN** setup runs on a Mac
- **THEN** it shows the emulator's data folder, the supported games found in it and the firmware version found in it, and asks for no path to it

### Requirement: Missing PS3 firmware is named

Setup SHALL say whether PS3 firmware is installed in the RPCS3 folder and what to do when it is not. A launch SHALL be refused without starting the emulator when firmware is missing, with a reason the phone shows.

#### Scenario: Setup with no firmware

- **WHEN** setup looks at an RPCS3 folder that holds no firmware
- **THEN** it says firmware is not installed and how a user installs it, and lets the user go on

#### Scenario: A launch with no firmware

- **WHEN** a phone starts a game on an install with no firmware
- **THEN** the phone shows that PS3 firmware isn't installed within a few seconds, and no emulator window or dialog appears on the TV

### Requirement: A refused launch says why

The phone SHALL show the reason the server gives for a launch it refuses, in words, not a status code.

#### Scenario: A launch the server refuses

- **WHEN** the server refuses a launch with a reason
- **THEN** the phone's message is that reason

### Requirement: Running setup again keeps the phones paired

Running setup again on an install that has a config SHALL start from that config and SHALL keep the pairing key, the port and the render setting.

#### Scenario: Reconfigure

- **WHEN** a user runs setup again, changes nothing and finishes
- **THEN** a phone paired before still controls the portal, on the same address

### Requirement: The app never creates the RPCS3 folder

The app SHALL write into the user's RPCS3 folder only when that folder exists, and SHALL name a missing folder on the TV and on the phone.

#### Scenario: The folder was moved

- **WHEN** the configured RPCS3 folder no longer exists at start
- **THEN** nothing is created at that path, the TV says the RPCS3 folder is missing and the phone's game picker says the same

### Requirement: Setup says what it writes

Setup and the install instructions SHALL say that the app sets three network settings in the user's RPCS3 config, which ones and why.

#### Scenario: The RPCS3 page

- **WHEN** a user reaches the page of setup that deals with RPCS3
- **THEN** the page names the settings the app will set in their RPCS3 config

### Requirement: A setup failure is shown

When setup is cancelled or the config can't be loaded, the app SHALL show the reason in a window and write it to a log before it exits.

#### Scenario: A config file that can't be read

- **WHEN** the app starts with a config file it can't parse
- **THEN** a window shows what is wrong and where the log is, and the log holds the error

### Requirement: The emulator doesn't outlive a failed launch

When a launch fails or times out the emulator process the app started SHALL be stopped, on Windows and on a Mac.

#### Scenario: A launch that times out on a Mac

- **WHEN** a launch on a Mac gives up waiting for the game
- **THEN** no emulator process the app started is still running
