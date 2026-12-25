# Spec Delta

## Purpose

How a phone becomes paired with the launcher, what a device that isn't paired is refused, how the server knows which phone is calling and what a page from another site can't do with a paired phone. The trust model is a home LAN over plain HTTP: having seen the code on the TV is the whole credential.

## ADDED Requirements

### Requirement: Opening the join address pairs a phone

A phone that opens the join address shown on the TV SHALL be paired with no further input, and SHALL land on the app at an address that no longer carries the pairing code.

#### Scenario: A scan of the TV's code

- **WHEN** a phone that has never met the launcher opens the join address from the TV's QR
- **THEN** it shows the profile picker, its commands are accepted and its address bar holds no pairing code

#### Scenario: A code the launcher doesn't know

- **WHEN** a phone opens a join address whose code isn't the launcher's
- **THEN** it lands on the app unpaired and is shown the pairing screen

#### Scenario: A paired phone opens the join address again

- **WHEN** a phone that is already paired opens the join address
- **THEN** it stays the same phone to the server and keeps its seat

### Requirement: A paired phone stays paired

A paired phone SHALL stay paired across reloads, a restart of the launcher and a setup run that keeps the install's config, until its browser's data for the launcher is cleared.

#### Scenario: The launcher restarts

- **WHEN** the launcher is quit and started again while a paired phone has the app open
- **THEN** the phone reconnects and its commands are accepted with no scan

#### Scenario: Setup is run again

- **WHEN** setup is run again on an install with paired phones
- **THEN** those phones are still paired afterwards

### Requirement: Pairing doesn't depend on the phone's clock

Whether a phone's request is accepted SHALL NOT depend on the time the phone's clock shows.

#### Scenario: A phone whose clock is wrong

- **WHEN** a paired phone whose clock is an hour off sends a command
- **THEN** the command is accepted

### Requirement: An unpaired device gets only the pairing screen

The launcher SHALL refuse every request for data, every command and the live connection from a device that isn't paired, and SHALL serve it only the app's page, its static files and the check that tells it whether it is paired. The page SHALL then show the pairing screen, which tells the user to scan the code on the TV.

#### Scenario: An unpaired device asks for data

- **WHEN** a device that isn't paired asks for the figure list, the profiles, a figure's picture or the portal's state
- **THEN** each request is refused and none of that data is sent

#### Scenario: An unpaired device opens the live connection

- **WHEN** a device that isn't paired tries to open the live connection
- **THEN** the connection is closed at once with a close code meaning "not paired", nothing else is sent and the device takes no seat

#### Scenario: A wrong PIN from a paired phone

- **WHEN** a paired phone sends a wrong PIN or is locked out
- **THEN** it is refused without being told it isn't paired

#### Scenario: A phone that loses its pairing while the app is open

- **WHEN** the user clears the browser's data for the launcher while the phone shows the portal
- **THEN** its next command is refused and it shows the pairing screen

### Requirement: The pairing code is given only to a paired phone

Nothing the launcher serves to an unpaired device SHALL carry the pairing code. The in-app invite code and a home-screen app's start address SHALL carry it only when a paired phone asks.

#### Scenario: An unpaired device asks for the invite picture

- **WHEN** a device that isn't paired asks for the in-app invite code picture
- **THEN** the request is refused

#### Scenario: An unpaired device asks for the app's manifest

- **WHEN** a device that isn't paired asks for the app's home-screen manifest
- **THEN** what it gets holds no pairing code

### Requirement: A home-screen app pairs itself

An app added to the home screen from a paired phone SHALL be paired when it is first opened, with no scan. An app added before this requirement existed SHALL be paired the next time it is opened.

#### Scenario: Add to Home Screen on an iPhone

- **WHEN** a user adds the app to the home screen from a paired iPhone and opens it from the icon
- **THEN** it shows the profile picker and its commands are accepted

#### Scenario: An icon pinned under the old scheme

- **WHEN** a user opens a home-screen icon that was pinned from a version that signed its requests
- **THEN** the app opens paired with no scan

### Requirement: A browser tab paired under the old scheme keeps working

A browser that holds the pairing key an earlier version stored SHALL become paired on its first load of this version, with no scan.

#### Scenario: A tab paired before the update

- **WHEN** a phone that was paired by an earlier version loads the app after the launcher is updated
- **THEN** it is paired without the user scanning anything, and the stored key is gone from the browser

### Requirement: The server decides which phone is calling

The launcher SHALL work out which phone a request comes from by the pairing it issued to that browser, and never from anything the request states about itself. A paired phone SHALL NOT be able to read or change the profile another connected phone has unlocked.

#### Scenario: A phone claims to be the other player

- **WHEN** a paired phone sends a request for a profile's figure data, an edit to it or a reset of it, stating whatever it likes about which session it is
- **THEN** the request is acted on for that phone's own unlocked profile or refused, and never for the other phone's

#### Scenario: A phone comes back

- **WHEN** a phone whose connection dropped connects again from the same browser
- **THEN** it takes back its own seat with its profile still unlocked and no PIN asked

#### Scenario: The same browser in two tabs

- **WHEN** a second tab of a paired browser opens the app while the first is connected
- **THEN** the newer tab has the seat and the older one shows the takeover screen and stays closed

### Requirement: Another site can't use a phone's pairing

A page from another site, open in a paired phone's browser, SHALL NOT be able to send the launcher a command or open the live connection as that phone.

#### Scenario: A command sent from another site's page

- **WHEN** a page from another site makes the paired phone's browser send the launcher a command
- **THEN** the command is refused and the portal doesn't change

#### Scenario: A live connection opened from another site's page

- **WHEN** a page from another site makes the paired phone's browser open the live connection
- **THEN** the connection is refused

### Requirement: Every build checks pairing the same way

A development build and a test build SHALL refuse what a release build refuses. No build SHALL accept a command from a device that isn't paired.

#### Scenario: An unpaired command to a development build

- **WHEN** a device that isn't paired sends a command to a development build
- **THEN** the command is refused as a release build refuses it
