# Spec Delta

## ADDED Requirements

### Requirement: Scripts keep state under their own name
A script that files its state under its placement's name SHALL find that state again each time the placement starts, the name read as the original reads it (the 32-bit FNV-1a of the placement's name, level 201's first vine-bridge activator's 179831879), so what a kid opened or grew stays that way once he has walked off far enough for it to sleep and comes back.

#### Scenario: Level 214's first locked door
- **WHEN** the hero opens level 214's first locked door, goes on into the second island's house and comes back out
- **THEN** the door stands open, as in all seven runs on the TV that watched it past the house (the au-name-checksum lane's five, its review's two, one of them resumed from a save an older build wrote)

#### Scenario: Level 201's first vine bridge
- **WHEN** the hero has grown level 201's first vine bridge and goes off until its activator sleeps, then comes back
- **THEN** the finished bridge stands again with one platform and doesn't grow a second time

### Requirement: A card pirate's level loads the card game's streams when asked
On a level that places a card pirate, the card game's three streams (the reward card's sprites, the board, the hand select) SHALL link beside the level, and a script's request for one SHALL start that stream's running placements, so what the pirate waits on after a game is set up by the stream's own scripts. Nothing of the level's own placements SHALL change for it.

#### Scenario: Dreadbeard's won game on hub stage 2
- **WHEN** a game against Dreadbeard on hub stage 2 ends won and his loot asks for the reward card's sprites
- **THEN** the sprite stream's startup sets the reward macro and he passes his wait for the sprites within 60 steps, nothing stopped

### Requirement: A report passes on the player's press
While a report the scripts put up after a find waits on its continue (a hat's, a treasure's, a soul gem's, a story scroll's, a charm's, a reward card's, the rewards'), the joined player's bottom face SHALL pass it as the original's accept does. No other script SHALL take that press as its accept, so a talk's yes-or-no stays the TV's to answer, and the d-pad, start, select and cancel SHALL pass nothing.

#### Scenario: Chapter 1's first hat box, the TV's own pass off
- **WHEN** its report is up and nothing is pressed for 300 steps, then the bottom face once
- **THEN** it holds unpressed and is gone 36 steps after the press

#### Scenario: A kid mashes attack through hub stage 1's talks
- **WHEN** the bottom face goes down two steps in every eight through Auric's and Hatterson's talks
- **THEN** each asks the TV its one question and ends on the TV's answer, at the steps it ends unmashed

### Requirement: A card game plays on the original's scripts
A yes at a card pirate in a run built to play card games SHALL run the original's own game: the hand the hand select's recommended-hand macro picks, the board's cursor and accept on the pad, the flips, the opponent and the end the scripts' own, each stone's deck and asset loaded as the board asks. The TV SHALL keep answering a yes as a quit until it draws the game.

#### Scenario: Dreadbeard's games quit, lost and won
- **WHEN** a game on hub stage 2 is quit at its first pick, the next is lost and its replay won
- **THEN** he goes on to wait for the player, the board starts its replay, and he goes on to wait for his loot's theatrics, nothing stopped

#### Scenario: A seeded game replays
- **WHEN** two runs play a game from the same seed and the same start
- **THEN** the board's every behaviour and the opponent's every pick come at the same steps

### Requirement: The hero returns after a card game
Once a card game's teardown asks for the hero's character again and no scene holds the players, he SHALL come back as a figure put back on the portal does, his own spawn sequence letting him go at its end.

#### Scenario: Dreadbeard's game quit
- **WHEN** a game on hub stage 2 is quit at its first pick and his quit scene ends
- **THEN** the hero is back, put back after the scene, and a full stick walks him over 3 units in 150 steps, nothing stopped

### Requirement: A long card sitting ends every game
A slide SHALL end where it stands once what it eases has left play: its receiver taken off or a sprite removed, or the placement whose own local it eases taken off. A looping slide on a board's sprite then holds no slider past the board, and every game of a long sitting ends.

#### Scenario: Thirty games at Dreadbeard in one run
- **WHEN** thirty games on hub stage 2 are quit at their first pick in one run
- **THEN** each ends, the sliders running as each ends 6 to 35 of the pool's 400

### Requirement: The board's player alone steers and quits it
While a played card game's board holds the hero's slot, the stick SHALL steer the board's cursor and walk no one, and only the walking pad's Start SHALL ask the quit; another pad's Start pauses the level as anywhere. At the quit's question the walking pad's B SHALL go back to the board, another pad's B leaving it up.

#### Scenario: Thirty played games on the TV
- **WHEN** thirty games at Dreadbeard are played to their ends by posted pads
- **THEN** each ends, and the hero stands where the board found him, 0.000 units off, until it lets him go

### Requirement: The card game's templates play their clips
The extract SHALL hold the card game's streams' and stones' templates' palettes, read by the levels' palettes rule, and a level that links the card game SHALL give those templates their clips' lengths, kinds, loops and names, so the board's flips time by them.

#### Scenario: A card stream's template on the TV's load
- **WHEN** the TV installs a level whose card stream places a template naming a model the card palettes hold
- **THEN** that template has the palette's lengths, loops and names, and the level's own placements none of them

### Requirement: The card game's opponent picks as its scripts read
The opponent's best-move roll writes the first move's stone into the move it chooses, which the typed set reference refuses, so the opponent SHALL never play the best move: the second at its call's second chance, else the last.

#### Scenario: A thousand games against Dreadbeard
- **WHEN** 1,000 seeded games are played against hub stage 2's Dreadbeard, his chances 70 and 70
- **THEN** of the full lists' picks the first is played none, the second within 5 points of 70% and the last within 5 points of 30%

### Requirement: A screen position off the disc reads x from its low half
A packed screen position the disc holds, a literal or a file's screen global, SHALL read x from its low half and y from its high, and keep one order inside the VM and the host, so the card board's neighbours, edges, cursor and camera agree on one axis and the HUD's places land on the original's: 15 of 51 of AC.13's HUD quads within 1 px of the oracle's, where the other reading fails its main box.

#### Scenario: A stone placed beside another on the card board
- **WHEN** a stone is placed with a stone one square across from it
- **THEN** its side facing that stone is the one compared, and the opponent's edge check for that side is on the column

#### Scenario: Fang's opponent's first roll
- **WHEN** 150 seeded weak games are played against Fang
- **THEN** his first roll lands near 2 draws in 101, 19 of 770 measured, its call's 1 rolled as `random 100` with both ends

### Requirement: A reference to a part of an engine member's packed value reaches the member
A reference bound to one part of a packed colour or screen position that the engine holds (a clone's tint alpha handed to a slide macro) SHALL name that part of the member: a write through it SHALL change that part of the engine's value and keep the rest, and a read through it SHALL read the engine's value anew. On the disc only a clone's tint alpha is handed so (16 places, Sprocket's and Oil Blazer's scripts); her turret's pieces draw 1-2 steps after their spawn and are whole after 5-11.

#### Scenario: Sprocket's turret fades in
- **WHEN** Sprocket builds her turret, each piece cloned at alpha 0 and its alpha handed by reference to her slide macro
- **THEN** each piece's tint alpha rises to 255 within a second of its spawn (5-11 steps measured) and the pieces are drawn

### Requirement: B at a question says no
At a dialogue's yes-or-no question B SHALL answer no, as the original prompt page's own back actions do, closing the question with no attack fired by that press.

#### Scenario: B at Dreadbeard's question
- **WHEN** B is pressed at Dreadbeard's question on hub stage 2
- **THEN** the question goes down unanswered yes, the hero attacks nothing on that press, and his next talk asks it again

### Requirement: A stone's name shows where the scripts show it
A card game's board SHALL show the name of each stone as it lands, while the board keeps its name box up, and the hand select SHALL name the stone a slot is set to while a hand is changed, each name the disc's string read at run time.

#### Scenario: Fangs' tutorial
- **WHEN** Fangs' first game on a fresh save is played to its win
- **THEN** a name shows over each of the nine stones placed, each the placed stone's own

### Requirement: The board's empty place is never drawn
From the step a card game's board goes until the pirate's scene aims the view, the TV SHALL draw the view from before the game in place of the board's empty place, cut to without easing.

#### Scenario: A game quit, lost and won
- **WHEN** a game is quit, one lost and one won, and their ends filmed at 60 frames a second
- **THEN** no frame between the board and the pirate's scene or loot shows the board's empty place

### Requirement: A chain peg spawns the chain it's handed as a template
A `control` of a placement its file holds as a template with no script of its own SHALL skip its block, so a script that controls what it's handed or else spawns a clone takes the spawn: level 205's chain peg spawns its chain at the peg (214's is handed one the same way), and the close-up looks from one of the chain's nodes to another, 12.00 m apart through the lock and the mash, never from a point onto itself.

#### Scenario: A Giant takes 205's chain
- **WHEN** a Giant takes the chain and mashes
- **THEN** the close-up's look-from and look-to stand apart on the chain and the view frames the Giant, never the sky

### Requirement: An asleep camera switch takes no camera
A placement with no script of its own that the activity rule holds asleep SHALL touch nothing when a script asks whether something meets its box: a camera switch with no activation range until a script wakes it, so its plane never takes the camera, and a box with a range, a trigger or a plane, while the hero stands beyond that range.

#### Scenario: Level 205's ramp east of the dock
- **WHEN** the hero walks up the ramp past `CameraSwitch_5.2-5.1`, asleep, and back down, twice
- **THEN** no step moves the eye more than 1 m or turns the look more than 5 degrees, and that switch's plane is never current

#### Scenario: Level 205's yard by Setup_003's fight
- **WHEN** the hero walks west out of `CameraSwitch_6-6.1`, past `CameraSwitch_6.3-6.4`, asleep, into the yard, then across `CameraSwitch_6.1-6.8`'s north face and back, twelve times
- **THEN** no step moves the eye more than 1 m or turns the look more than 5 degrees, only cameras 6.1 and 6.8 are in use at the face, and no asleep switch's plane is ever current

### Requirement: A woken placement starts from its file's sizes
A placement woken with its locals made anew SHALL start its STARTUP from its file's collision width, length and height, as on the level's first wake, so a script that sizes itself from its own sizes builds the same thing at every wake: a spike gate's row stays whole however often its hero walks out of its range and back.

#### Scenario: Level 205's key door post
- **WHEN** a Giant breaks the barrels by the key door's house, then goes out of its post's range and back three times
- **THEN** the post's row stands at five spikes each time, until the shop's button takes it off

### Requirement: A dying creature knocked into the void ends its death
A dying creature (its solid meeting actors no more) with nothing under it in the ground finder's reach and nothing over it SHALL have a measurement to its ground taken to where it stands, so a death that waits on its landing ends and the creature leaves the sets that wait on it; one whose solid still meets actors keeps no ground and still falls to its death.

#### Scenario: Level 208's Setup_004 ledge
- **WHEN** a death blow knocks an Ice Chompy off the ledge into the void
- **THEN** it takes itself off within a few dozen steps, the controller comes off and jump pads (4) and (5) turn on

### Requirement: A thrown thing in flight touches by its solid as its file lays it
A launched actor (a shot or a thrown thing in flight) SHALL answer the scripts' touch with its solid turned by the solid's own angles as well as its own, so a spear whose capsule lies along it meets what it flies into at its own height, not a pole standing over it.

#### Scenario: Chill's first throw on 213
- **WHEN** Chill stands at anchor A facing `gourd_01(10)`, then `pottery_2(5)`, and throws once
- **THEN** each breaks on that throw, as the oracle's do

### Requirement: A roller set going along the ground rolls and slows
An actor its scripts gave `move type` 2, with no walker, set going with under 0.05 ft/s up while its bottom is within 0.1 m of its ground SHALL roll on: it follows the ground, slides off what it meets and slows by its own ground deceleration. One set going higher flies and stops where it lands; anything else its scripts set going (loot, a homing actor) is placed, never rolled.

#### Scenario: Level 210's bomb at the line's wall
- **WHEN** a small figure pushes the rolling bomb toward the near wall on stream 5489
- **THEN** it rolls into the wall and the wall comes down after 2 pushes, at step 255

#### Scenario: Level 209's dropped gear
- **WHEN** a `3_Pandoran_Gear` drops on the slope past Setup_006 and its script sets it going 0.11 ft/s every step
- **THEN** it stays where it settled, as on 360adabc, rather than rolling 17 m off the ledge
