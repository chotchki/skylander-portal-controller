# Spec Delta

## ADDED Requirements

### Requirement: A level's end takes the hero into the next level
When a level's own scripts end it and name the next level, the TV SHALL hold the level within 1.1 s, read the next (extracted on its first entry: level 214's 432 MB in 4.6 s) and enter it with the hero in it, the portal's figures as they stood, the first placed that walks joining that level's own scripts with his experience and gold, within 14 s of any movie the end queued being over on a first entry and 4 s after. Chapter 1's end SHALL lead to level 214, on a first run too.

#### Scenario: Chapter 1's end
- **WHEN** the hero reaches chapter 1's end
- **THEN** the level holds, and level 214 shows with him in it, walking on his own scripts, his experience as it was

#### Scenario: Chapter 1's end on a first run
- **WHEN** the hero reaches chapter 1's end before the interface's part has landed
- **THEN** the end waits, named in the TV's report, and level 214 is asked for within 2.1 s of the part landing

#### Scenario: Another level asked for while he walks
- **WHEN** a level is asked for by name while the hero walks a level
- **THEN** the level holds until the asked one is read, then that level shows with him in it and the same figures on the portal

### Requirement: Chapter 1's outro plays to its end
When chapter 1's end wakes its outro, the TV SHALL play the outro's cutscene to its end with nothing skipped: Norticus and the three Mabu drawn at 140 % in their hats, the Mabu walking to their waypoints, its four lines voiced in order, its scenes in order, and its own level end naming level 214, nothing stopped in the run: shown within 1 s of the dev entry's end anchor, the level held for what follows within 13 s (12.52-12.57 s measured).

#### Scenario: The dev entry's end anchor
- **WHEN** the hero is set down on the outro's waypoint
- **THEN** Norticus and the Mabu are drawn and play their scene, then the level holds for level 214

### Requirement: A level's end runs its own sequencing
When a level's own scripts record its end, the TV SHALL run the original's end-of-level sequencing from the next game step, its states the scripts' own: the gameplay paused, the HUD hidden, the music faded, the fanfare, the completion screen until a continue, the movie the end queued, then its level asked as the original's switch asks it (chapter 1's 214 three steps after FMV02), nothing stopped and no pad moving the hero or pausing meanwhile.

#### Scenario: Chapter 1's end
- **WHEN** chapter 1's outro records its level end
- **THEN** the fanfare starts in the next step, the completion screen holds until a continue, FMV02 plays, and level 214 is asked for

#### Scenario: The players held through it
- **WHEN** a player holds the stick and presses an attack or Start between chapter 1's end and level 214's ask
- **THEN** the hero stands where the outro left him, no attack reaches his scripts and the level doesn't pause, its clock running on

#### Scenario: A run that can't sequence it
- **WHEN** the scripts that run the sequencing have stopped in play, its completion screen up or not
- **THEN** the screen goes, and the TV still plays the movie the end queued and asks for the level it named

#### Scenario: The completion screen's tally
- **WHEN** the completion screen comes up and its tally runs through the tabs
- **THEN** each row slides in with its count sound, a row done this run has its check slammed in with the checked sound, a tab's earned star slams in with its landing sound and shakes the screen, and the pads do nothing until the tally's over

#### Scenario: The completion screen's fireworks
- **WHEN** the tally's last tab is out with all three stars earned
- **THEN** rockets rise from the screen's middle and burst in the scripts' colours over the panel, never more than 20 up, for 8 s and until the last is gone, the pads coming back then while the last bursts fade out, and nothing of them is left once those have or once the level goes

### Requirement: The TV says why it holds a level
While the TV holds a level for its end's movie to convert on its first play (FMV02's 26.9 s on the Mac), or for the next level to be read, it SHALL show over the held level what it's getting ready and, for a level's read, how far it has got.

#### Scenario: FMV02's first play
- **WHEN** chapter 1's end hands FMV02 over and the extract doesn't hold it yet
- **THEN** the held level shows that FMV02 is being got ready until it plays

### Requirement: A level end's movie plays on the TV
When a level's end queues one of the disc's movies (chapter 1's FMV02), the TV SHALL convert it into the extract on its first play with the level held (FMV02's 218 MB in 28 s measured), then play it full screen with its sound, the level and its sounds held, △ or Start on any pad ending it, and go on to the next level after it. A second play SHALL convert nothing and start within 1 s; one that won't convert or open SHALL end at once, why in the TV's report.

#### Scenario: FMV02 after chapter 1
- **WHEN** chapter 1's outro ends for the first time on a dump
- **THEN** FMV02 is converted with the level held, plays with its sound, and level 214 comes after it

#### Scenario: The movie skipped
- **WHEN** a player presses △ while the movie plays
- **THEN** it ends and the next level is asked for

### Requirement: A level's clones draw their templates' models
A clone a level's scripts make SHALL draw its template's model off the level's own props, static as a prop, skinned as a creature whether or not a script runs it, unless every material is alpha-blended at a tint alpha of 0 with no tint track raising it (10 models over the disc) or it is a Titan pebble. Chapter 1's start SHALL draw 8 of the 14 templates it clones, as before, and no pipeline SHALL compile after a level shows (none in 10,040 frames on level 214).

#### Scenario: Level 214's start
- **WHEN** level 214 starts with a hero joined
- **THEN** its six red push blocks, the spike gate's spikes, holes and lock, the Chompy pods and the undead Chompies draw, and the pebbles don't

#### Scenario: A marker's clone
- **WHEN** a script clones a template whose model shows nothing (`inviso.mdl`)
- **THEN** the clone draws nothing

### Requirement: A clone of a hero's own body draws with his body
A clone a joined hero's scripts make of a template whose model is his own body SHALL draw with the model, clips and attach nodes the TV draws him with, what hangs on its nodes riding them; the clone his join makes of his own placement SHALL NOT draw a second him. On the dump three templates do: Stealth Elf's decoy, her legendary's and Lightning Rod's upgrade avatar.

#### Scenario: Stealth Elf's decoy
- **WHEN** Stealth Elf's second action runs
- **THEN** her decoy runs ahead with a knife in each hand while she is unseen, and goes with them

### Requirement: Level 214's bombs open its walls
On level 214 a hero within 10 ft across and 8 ft up or down of a spawner's bomb SHALL carry it 12 ft over his pivot (22 for a Giant), a tap of the fourth action (△) SHALL throw it, and its burst SHALL open every breakable castle wall within 20 ft, the wall and its solid gone within 0.6 s of the throw, so the pods' fight is reached on foot. A spawner SHALL clone a bomb only while none of its own stands and no player carries one.

#### Scenario: The wall before the pods
- **WHEN** the hero carries a bomb to the castle wall before the pods and taps △
- **THEN** the bomb flies, the wall falls in pieces and he walks through to the fight

### Requirement: Level 214's second island plays to its second ship part
Past level 214's second locked door its scripts SHALL run on foot to the second ship part: Setup_004B's lobber comes down off his 12 m ledge and its closets' eight waves come on; Setup_005's Chompies chase the Mabu into his house; the key in the room under it readies the helper's fight; the jump pads carry a hero up to the second key; the door of two locks opens to both; Auric's scene wakes the part, and taking it starts the sail to the third island.

#### Scenario: From the second door to the sail
- **WHEN** a hero walks on from the second locked door, beats what comes at him, takes both keys and turns them in the door of two locks
- **THEN** Auric's scene plays, the ship part wakes, a press by it takes it and the sail plays, no script stopped

#### Scenario: Short of a key at the door of two locks
- **WHEN** a hero comes within 20 ft of the door's pan short of a key
- **THEN** he's held while a pan shows each key he lacks, 5.6 s for both and 2.5 s for one, and let go, the door shut

### Requirement: A level's food heals a hero
Every level's food SHALL run its own scripts: a hero within 8 ft eats it at any health and it goes, healing him by 100 at the default difficulty, and it stops no one. A beaten enemy worth over 5 experience counts the combat system's food counter down, 9 to 15 kills at a time at the default skill, and at 0 leaves one of the level's food set where it fell, which rises, lands and waits. A pie its script ties to a later adventure takes itself off until that's done.

#### Scenario: A hurt hero walks into food
- **WHEN** a hero at 100 of 290 walks into a placed food
- **THEN** he reads 200, the food is gone and no script stopped

#### Scenario: A kill drops food
- **WHEN** the food counter reaches 0 at a kill
- **THEN** one of the level's food set lands by it and heals a hero who walks to it as placed food does

### Requirement: Level 214's intro hands the hero over on its ship
Level 214's intro SHALL hold until a hero's minion is in, then play its ten scenes to their end (52.9 s, Flynn and Cali in them, its ten lines whole) or end on a player's △ past its first second, and hand him over on the ship's deck at (-9.14, -12.58, 18.10), 4.3 m from the level's start marker, every placement it took off back as its file has it and the ship's engine, masthead and roof standing once each, nothing stopped.

#### Scenario: Chapter 1's end into level 214
- **WHEN** chapter 1's end takes the hero into level 214
- **THEN** the intro plays through, then he stands on the ship's drawn deck, one engine on it, the dock's props back around him

#### Scenario: The intro skipped
- **WHEN** a player presses △ in the intro's second scene
- **THEN** it ends within two steps, Flynn's line with it, and he stands on the deck as it hands him over

### Requirement: A cutscene's objects are defined by their placements
A level placement whose script defines a cutscene object into a file structure (Flynn's and Cali's definitions, awake from the load: 15 on 9 levels) SHALL run on the TV, with the script of the template it names as the object's actor, so every cutscene that adds the object to a scene finds its actor.

#### Scenario: Level 214's sail
- **WHEN** the hero takes the first ship part
- **THEN** the sail plays its eleven scenes to their end, Flynn and Cali in them, and sets him down on the second island's ship

### Requirement: A cinematic's camera shot lasts its clip
An animator camera's shot SHALL last its clip's length as its palette holds it, a clip past one Havok block read block by block: chapter 1's outro's second scene 10.0 s, level 214's intro's camera scenes 3.00, 2.30, 1.97 and 3.97 s, its sail's 3.13, 2.93, 2.17 and 4.67 s.

#### Scenario: Chapter 1's outro
- **WHEN** the outro reaches its second scene
- **THEN** it lasts 10.0 s and Norticus' last line is over by the level change

### Requirement: Level 214's bomb comes back to its spawner
A level 214 bomb SHALL stand again on the spawner that cloned it within 1.3 s of its burst, waiting to be taken, nothing left at the blast and its burst sounding once, and taken again it SHALL open the next castle wall, so one spawner's bombs open the wall before the pods, the wall past them and the wall before Eon's elemental hint in turn.

#### Scenario: The wall past the pods
- **WHEN** the first bomb has opened the wall before the pods
- **THEN** the bomb is back on its spawner, and carried to the wall past the pods and thrown it opens that wall too

### Requirement: Level 214's second fight
On level 214 Setup_002's controller SHALL wait at its first trigger for Eon's elemental hint, which plays its line as the hero walks into it, holding him, and goes 8.7 s after the line starts (77 steps with no recording); at its second trigger its four undead Chompies SHALL run in and fight (beaten in 3.6 s on the Mac); the two Elf Nears SHALL spar unhurt by any attack (48 of 48 hp after 1,500 steps of mashing) until a bomb opens their wall, then play their scene and fight, nothing stopped.

#### Scenario: Past the wall beyond the pods
- **WHEN** the hero walks past the opened walls into Eon's hint and on to the second trigger
- **THEN** the hint's line plays, the four Chompies run in, and beaten they pay his figure experience

#### Scenario: Attacks among the sparring elves
- **WHEN** the hero, set down among the two Elf Nears behind their shut wall, attacks them
- **THEN** neither loses health, and once a bomb opens their wall and their scene is over both can be beaten

#### Scenario: A lob in flight as an elf dies
- **WHEN** Eruptor's lava lob is in flight as a beaten Elf Near's dead state takes its shape off
- **THEN** the lob doesn't burst on it, and the portal manager and the camera's scripts run on

### Requirement: Level 214's rise over its push blocks
On level 214 the three push blocks by the pods SHALL each move 15 ft along its track when the hero walks into it on the stick and drop into the channel below onto its end marker (within 0.4 m), inactive, level with the terrace; the three SHALL bridge the channel up onto the rise holding the second bomb spawner, whose south ridge (1.8-2.4 m) no walk crosses; its bombs SHALL open the walls beyond, thrown over the ridge or carried round off the rise's east edge.

#### Scenario: From the east terrace
- **WHEN** the hero pushes the first block, then the stacked pair, then the top one from the first's top
- **THEN** the three lie inactive on their end markers and he walks over them onto the rise

### Requirement: Level 214's jump pad to the first ship part
Once both elves are beaten, level 214's first jump pad SHALL launch a hero standing on it at its own pitch and speed (80° and 90 ft/s) along his facing, his ground speed in the air his stick's: let go, the launch's ground speed is taken off and he goes 9 m up and comes back down on the pad; held toward the first ship part, he lands on the ledge holding it, where a press takes it.

#### Scenario: On the stick toward the part
- **WHEN** the hero walks onto the pad holding the stick toward the first ship part
- **THEN** he flies onto its ledge, and a press takes the part and the sail sets him on the second island's ship

### Requirement: Level 214's second island's first fight
On level 214's second island, the hero walking off the ship to Setup_003's trigger SHALL have its controller wake its Tree Rex and four undead Chompies; the Tree Rex SHALL eat one Chompy, and the rest and the Tree Rex (89 hp) SHALL be beaten by his attacks (all five gone in 23.2 s on the Mac), nothing stopped.

#### Scenario: Off the second island's ship
- **WHEN** the hero walks off the ship to Setup_003's trigger and fights
- **THEN** the Tree Rex eats a Chompy, and the other three and the Tree Rex go down

### Requirement: A Tree Rex's homing charge
On level 214 a Tree Rex's ranged attack SHALL make a homing charge 10 ft in front of it, which its script steers at its target at 25 ft/s turning at most 50°/s with no body, so nothing it meets stops it, for 2.5 s at most, laying a trail of dirt mounds; within 4 ft of a creature it SHALL strike it (17-20 to Eruptor as measured, his armour turning some or all), a bramble standing 1 s, and go 1.2 s after its strike, or 0.2 s after its time runs out.

#### Scenario: The hero walking at the Tree Rex
- **WHEN** the Tree Rex throws its charge as the hero walks at it from Setup_003's trigger
- **THEN** the charge comes at him across the ground, strikes him and goes

### Requirement: A carried bomb counts down
A level 214 bomb carried SHALL clone a countdown timer at each count past its first, its id the count (11 to 1, 1.1 s apart), each following its bomb by `move to` at its own 17 ft/s with no body and taking itself and its sprite off 2 s after it's made, and the bomb SHALL burst at 0, 12.1 s after the take, nothing stopped.

#### Scenario: A bomb carried to its burst
- **WHEN** the hero takes the first spawner's bomb and walks about with it
- **THEN** eleven timers follow it in turn, each gone 2 s on, and it bursts in his hands

### Requirement: Level 214's locked door and its fourth fight
On level 214's second island the hero SHALL take the key in the lobe below the gangplank's yard by walking into it, and a tap of △ by the yard's locked door SHALL open it; past it Setup_004's second trigger SHALL send its Mabu along his waypoints into the house by the yard, and its three Elf Nears, its Tree Rex and its Chompy spawner SHALL be beaten by his attacks, nothing stopped.

#### Scenario: Through the locked door
- **WHEN** the hero takes the key, taps △ at the door and walks on to Setup_004's triggers
- **THEN** the door opens, the Mabu runs into the house, and the five are beaten

### Requirement: Level 214's second island after the sail
Once level 214's sail is done or skipped, what its cutscene took off SHALL stand again as its file has it: the second island's ship the hero is set down on, the island's NPCs and the ship's doors and hatches, since a reset of a set of placements resets each one and keeps the set.

#### Scenario: The first ship part taken
- **WHEN** the hero takes the first ship part and the sail plays to its end, or a player skips it with △
- **THEN** he stands on the second island's ship at (-383.18, -12.58, 714.41), the ship, `Flynn_Island_2` and `Door_(1)` standing again

### Requirement: A level's own emitters draw where they stand
Every emitter a level's own file places SHALL draw where the file puts it: one with an activation range while the hero is within it in feet (from the level's start before he's in), its particles living out their lives once he leaves; one with neither range nor buffer always; a template never (the disc places 15,383: 2,343 ranged, 25 always, 12,986 templates). A clone a script makes of a level's template SHALL draw its generators, no pipeline compiling for them once a level shows.

#### Scenario: Chapter 1's start
- **WHEN** chapter 1 starts with Eruptor on the portal
- **THEN** the dust motes 5.7 m from the start drift there, and the waterfalls' spray and the rest of its 31 stand nowhere until he comes within their range

#### Scenario: A breakable's dust
- **WHEN** a script clones one of the level's own templates, a breakable's dust
- **THEN** the dust draws off that template's generators

### Requirement: A burst refills while its emitter is on
A generator at a burst's rate (9999 a second) SHALL make its most alive at once and, while its emitter is on, fill each place again as its particle dies, making none past its most once the emitter is off, so an experience orb's one-particle glows (0.3 s a life) stay lit while the orb is out, as the original's still are 10 s after the fight.

#### Scenario: Orbs left on the ground
- **WHEN** Eruptor beats a Chompy at anchor B and its experience orbs lie on the ground
- **THEN** each orb's two glows are drawn 10 s later, two particles an orb

#### Scenario: An eruption's drops
- **WHEN** Eruptor erupts and the eruption's head stays on past its drops' 1.0 s
- **THEN** a second round of drops comes as the first dies, and none after the head is taken off

### Requirement: Into an interior and out
A hero walking into an interior's box on any level SHALL be taken to its room: the screen darkening to black over 0.5 s, the hero set down 0.2 s later 1 ft behind the room's arrival waypoint facing as it does, the screen lifting over 0.5 s as the interior's camera takes the view, the room's exit box made; walking into that box SHALL take him back out the same way, 1 ft past the door's waypoint facing out, his health and what he carries kept.

#### Scenario: Chapter 1's cave
- **WHEN** the hero, the first fight won, walks into the cave's mouth
- **THEN** the screen goes black, he stands in the cave 0.7 s after the darkness began, within 1 m of where the original stood him, and the cave waits for his exit 1.35 s after it began

#### Scenario: Level 214's house by the yard
- **WHEN** the hero walks into the house the Mabu ran into, takes its room's bomb and walks into its exit's box
- **THEN** he stands outside its door with the bomb still over him, which opens the wall before the second key

### Requirement: Chapter 1's first cave's people
As the hero comes into chapter 1's first cave, its scene SHALL stand Norticus in his turban, a Mabu with his hammer and one with his brick, each on his own animation, and the Giant where the original's scene stands them, the interface hidden. Once it lets the hero go, Norticus SHALL lead him on in his turban and the two Mabu SHALL be back at work where they stood, each holding his own.

#### Scenario: Into the cave from its mouth
- **WHEN** the hero, the first fight won, lands in the cave
- **THEN** 6.5 s on Norticus, the two Mabu and the Giant each stand within 0.1 m and 1 degree of where the original's do, each with what he holds

#### Scenario: The scene over
- **WHEN** the cave's scene lets the hero go
- **THEN** Norticus walks ahead of him in his turban and no other turban is left in the cave

### Requirement: Chapter 1's people past its first cave
Past chapter 1's first cave the TV SHALL draw its people where their scripts have them, each in what it wears and holds: the Mabu by the pit, Norticus at the second cave's top, who leads the hero on and goes, the Mabu by the life area, Norticus at the quarry, who leads him 5.4 m up its slope and stands at its top on the ground, and the Mabu at work along the way, each within 0.2 m of the ground under it on the disc's walk. A hero SHALL get past each on foot.

#### Scenario: Up the quarry's slope
- **WHEN** the hero walks up the quarry's slope from the air area
- **THEN** Norticus walks ahead of him on the slope in his turban, stands at its top within 0.3 m of the ground, and the hero walks on past him

### Requirement: An enemy's intro names him
When a level's scripts play an enemy's intro with a name card, the TV SHALL show the enemy's name for as long as the scripts hold it, in the TV's own look, and any hint the scripts queue for after the scene for its stay. Neither SHALL show under a portal alert, nor a hint while a scene hides the interface, and neither SHALL cover the pause overlay, the completion screen or a modal.

#### Scenario: The lobber's intro
- **WHEN** the hero sets off Setup_004B on level 214
- **THEN** the lobber's name shows over his intro for 2.2 s, and once the scene ends the hint shows for about 4 s

### Requirement: Level 214's third island
The third island SHALL play from the second ship part to the level's end on the original's own scripts: the flight with the hero riding the ship, Flynn sending him to Persephone, the drawbridge dropping once she's been visited, Setup_006's fight, each turret shot from by the stick with its calibration and padlocks, the pad, the block bridge, the second gate, the third ship part and its outro.

#### Scenario: The flight
- **WHEN** a hero takes the second ship part
- **THEN** its cutscene plays its nine scenes, carrying his body on the rig's and the ship's nodes with his controller and body off, and sets him down on the third island's ship, the scene's MoneyBags at 120 %

#### Scenario: A turret
- **WHEN** a hero enters a turret by its prompt, moves its pointer onto the calibration circle and then onto a padlock with the stick and fires
- **THEN** the shot flies to the padlock and breaks it, and the last padlock's gate opens and lets him out

#### Scenario: Out of a turret
- **WHEN** a turret's game ends, its padlocks shot or its health gone
- **THEN** the hero hops out over its rim and lands on the ground by the spot its get-out works out, 9 m from the first turret's middle and 11 m from the second's, and a turret lost takes him in again by its prompt

#### Scenario: The level's end
- **WHEN** the hero takes the third ship part
- **THEN** its outro plays its seven scenes and the level's end names the village, which goes to hub stage 1

### Requirement: Level 201's start
Level 201 SHALL start where its intro hands the first player over: the intro held for his join and played or skipped by △, him then on the ground at its path's end, walking on the stick.

#### Scenario: From the hub
- **WHEN** Flynn's ready question is answered yes on hub stage 1
- **THEN** level 201 reads on its first entry, its intro plays, and he walks from where it hands him over with nothing stopped

### Requirement: Level 205's start
Level 205 SHALL start where its intro sets the first player down: the intro held for his join, then played (the landing pod, Flynn, Cali and the mechanic in its eleven scenes) or skipped by △, him then on the ground about (146.8, 14.6, 252.0) with the HUD back, walking on the stick, the intro's Flynn, Cali and mechanic gone.

#### Scenario: From the hub
- **WHEN** Flynn's ready question is answered yes on hub stage 1 on a save past level 201
- **THEN** level 205's intro plays, and he walks from where it sets him down with nothing stopped

### Requirement: Level 208's start
Level 208 SHALL start where its intro walks the first player in: the intro held for his join, then played (the landing pod flying him, Flynn, Cali and the Hermit in over the level to the snow plaza, its five scenes) or skipped by △, him then on the ground about (12.1, 10.2, -9.5) with the HUD back, walking on the stick.

#### Scenario: From the hub
- **WHEN** Flynn's ready question is answered yes on hub stage 1 on a save past level 205
- **THEN** level 208's intro plays, and he walks from where it hands him over with nothing stopped

### Requirement: Level 208's way out of its start plaza
Level 208's start plaza SHALL open south by its own scripts: a hero walking into the exit's trigger plays the Ice Chompy's reveal once (its card, its Chompies drawn) and takes the trigger off; the brick wall past it stands, holding him, until his attacks beat it, its bricks blown apart and gone, its box off; then he walks on to Setup_002's place.

#### Scenario: Out of the plaza
- **WHEN** a hero handed over by 208's intro holds the stick south and attacks the wall where it holds him
- **THEN** the reveal plays once, the wall falls to his attacks and he reaches Setup_002's place with nothing stopped

### Requirement: Level 208's first fights
Level 208's first fights SHALL run on their own scripts: out of the reveal its five Ice Chompies notice a hero, chase him and breathe ice on him until beaten; at Setup_002's trigger its controller sets its two spinning Cyclopes on him, with both beaten Noodles' first-gate scene plays, then its heavy Biclops and three more Cyclopes come, and with all six beaten the controller takes its set off and the spike gate by the spinners lowers.

#### Scenario: The Chompies and Setup_002
- **WHEN** a hero past the snow wall stands among the Chompies, beats them, then fights from Setup_002's trigger
- **THEN** they hurt him and fall, Setup_002's six fall in its order with Noodles' scene between, its controller ends and the way past the spike gate opens, with nothing stopped

### Requirement: Level 208's first beam puzzle
Level 208's first ice block SHALL melt by its beam puzzle: once the block's scene ends the start's beam lights the pivot's crystal, each talk-button press at the pivot's switch turns the pivot and the pieces on it 45°, and the pivot's own beam, reaching the block, melts it off the terrace's way west to the river.

#### Scenario: The terrace's ice block
- **WHEN** a hero on the lower terrace presses △ at the pivot's switch until its beam reaches the ice block
- **THEN** the block melts and goes, and he walks west to Setup_002's trigger with nothing stopped

### Requirement: Level 208's way past its second ice block
Level 208's second and third ice blocks SHALL melt by their own beam sets, a cone looked from a crystal hung on another actor measured from that actor's pivot (the second's relay sees its block 2.56° off its facing from the push block's pivot, 3.09° from its own node, past the 3° half width); between them two brick walls lay their bricks as he comes and fall to his attacks.

#### Scenario: West of the river wall
- **WHEN** a hero pushes the second push block to its track's end and presses △ at the pivot's switch, then walks west attacking the walls and pushes the third push block south
- **THEN** the second block melts, both walls fall and the third block melts, with nothing stopped

### Requirement: Level 208's fourth ice block and the fights past it
Level 208's fourth ice block SHALL melt by set 3's push block taken back to its placed spot (two pushes north, two east) and a press at the fourth pivot's switch; past it Setup_003's nine foes and Setup_004's seventeen fight on their own triggers, armour taking a Cyclops's hits first, the slope's blocker solid until a player stands before it and each snowman bursting as a player runs into it (headless the block gone at step 6142, Setup_003 over at 9673).

#### Scenario: The fourth block and on
- **WHEN** a hero pushes the third push block back north twice and east twice, presses △ at the fourth pivot's switch and walks on to Setup_003 and Setup_004
- **THEN** the fourth block melts, both fights' foes fall to his attacks and a Giant walks into Setup_004's yard, with nothing stopped

### Requirement: Level 208's ledge bombers and big battle
Level 208's ledge bombers SHALL fall to their own bombs and its big battle SHALL run on its own controller: a bomber's grenade lands as a bomb a hero walks into and throws with △ at the bombers; with the yard's set gone two jump pads come on, each throwing him along his facing; brick wall (4) breaks to his attacks; the arena's controller sends its 28 foes in waves, at most 12 awake at once, and then a pad lifts him back up (headless Eruptor topped up under half: off at step 14,934, 2 top-ups).

#### Scenario: From the yard's ledges to the plateau
- **WHEN** a hero beats Setup_004's floor, throws the bombers' bombs back, rides pads (4) and (5) facing north, breaks the wall, drops into the arena and fights there
- **THEN** both bombers fall, the big battle's controller comes off with all 28 beaten, and pad (15) lands him on the plateau, with nothing stopped

### Requirement: Level 208's keys, robot's reveal and end
Level 208 SHALL end by its own scripts once its keys are used: a hero carries all three at once and each △ at the door puts one in its next lock; the third opens it, and the robot's reveal wakes the fifth beam set; pivot (4) turned, two blocks pushed onto the crystal's line and the third into its drop, pad (7) and pivot (5) wake the closing scene and the move to the hub (headless Eruptor at step 19,312; on the Mac from the reveal, no top-up).

#### Scenario: From the plateau to the hub
- **WHEN** a hero with the arena's key fetches the two far keys, taps △ before the door's locks and works the fifth set
- **THEN** the door opens, the reveal plays, the closing scene plays and the level changes to the hub, with nothing stopped

### Requirement: Level 208's river edge
Level 208 SHALL bring a hero who goes over the frozen river's north edge back up: the level's mesh leaves a 4 m gap where the river's floor runs to a 20 m drop, and the jump pad at the drop's foot carries him back onto the river (headless 25 s from the edge; on the Mac he was back up 5 s after reaching the pad).

#### Scenario: Over the edge and back
- **WHEN** a hero holds the stick north over the gap and then walks onto the jump pad below
- **THEN** he lands back on the frozen river

### Requirement: Level 208's ice traps and jump pads
Level 208 SHALL run every ice trap and jump pad it places by its script: a trap a hero touches hurts him 2 to 5 and knocks him back, at most once a second, and a pad throws whoever stands on it along his own facing at its angle and speed, onto ground he walks on from (headless: 21 of the 22 awake traps met, the 22nd on a lip with no floor at its height; all 13 awake pads, 6-33 m up).

#### Scenario: Into a trap and onto a pad
- **WHEN** a hero holds the stick into an ice trap, then walks over a jump pad with the stick held on
- **THEN** he's hit about once a second, each hit 2 to 5, and the pad lands him on ground he walks on from

### Requirement: Level 205's way off its start island
Level 205's crane SHALL lay its boat east from the Giant Pirate Head's stage to the far pier, its hint pan to the wheel at the pier's south end, and the wheel's talk button swing the crane and its mast 90° so the boat lies from the pier's end to Setup_001's yard, a second press swinging them back.

#### Scenario: Off the island
- **WHEN** a hero handed over by 205's intro crosses the boat, comes to the pier's end and presses △ at the wheel
- **THEN** the hint pans to the wheel, the crane turns once, and he walks over the boat into Setup_001's yard with nothing stopped

### Requirement: Level 205's first yard
Level 205's first yard SHALL fight on its own controller: once the crane has turned, a hero at its trigger raises the yard's gate, a Cyclops Near steps out of the house by the water and its intro shows the Cyclops' card once for 3.5 s, then two more Cyclopes and two lobbers fight; the first Cyclops beaten takes the gate down, and with all five beaten and the yard's far trigger crossed the controller takes itself off.

#### Scenario: Into the yard
- **WHEN** a hero walks over the turned crane's boat into Setup_001's yard and fights what wakes
- **THEN** the Cyclops' intro plays once with its card, the five fall, the gate goes and the controller ends with nothing stopped

### Requirement: Level 205's way on to Setup_002's end
Past its first yard, level 205 SHALL lay the jump pad up to the first key, open the key door on it, swing Blobbers' crane by its wheel so three push blocks go aboard and into the channels, wake Setup_002 in its yard, open the card house for the pirate, and, Fangs' game won, lower the house's two gates for its key, which carried back sets Setup_002's fight off to its controller's end (headless step 17,189 of a walk from the hand-over).

#### Scenario: On from the first yard
- **WHEN** a hero past the first yard takes the pad, the key door, the crane's three turns and pushes, the card house with Fangs' game won, and carries its key back
- **THEN** Setup_002's fight runs to its controller's end with nothing stopped

### Requirement: Level 205's way on to Cali at the galleon
From Setup_002's end, level 205 SHALL let the card house's key open the key gate west of Blobbers' crane, reached over its boat turned west, close it behind a hero in Setup_003's combat area and send Setup_003's foes out of the house by the galleon, and with its twelve off play Cali's scene there to its end, handing her back at her place to wait on the galleon pulled in.

#### Scenario: Through the key gate
- **WHEN** a hero carries the card house's key from Setup_002's end, turns the crane west, opens the key gate and fights Setup_003's twelve
- **THEN** Cali's scene at the galleon plays to its end and she waits at her place, nothing stopped

### Requirement: A hero on an unposed camera wakes the level from where he was
A hero hung on what rides a scene's camera rig that no pose has reached SHALL wake the level from where he was last measured; carried by anything posed, a rig, a ship or a turret, from where he is. Headless 205's intro holds its pod and him at the world's origin, 137 ft from Setup_004's controller; on the TV the flyover passes 195 ft from it at its nearest, outside the 160 ft that plays its Biclops' intro.

#### Scenario: Level 205's intro
- **WHEN** level 205's intro flies the joined hero on its landing pod over the level, headless or on the TV
- **THEN** no setup's enemy intro plays before he's handed over

### Requirement: Level 205's people
Level 205's people SHALL stand where their scripts stand them, drawn awake on their own models, the talk prompt by each near a hero, a talk played to its end on the talk button and the hero handed back. Bowers the mechanic sleeps through the intro, which talks in his stead, and stands by the start after it. The TV answers a card pirate's yes by telling him his game was quit.

#### Scenario: The mechanic by the start
- **WHEN** a hero handed over by 205's intro walks to Bowers and presses △
- **THEN** the prompt hangs by him, his talk plays to its end, and the hero walks on with nothing stopped

### Requirement: Level 205's end
Level 205 SHALL end as its scripts end it: once all 17 of Setup_005's foes are off and Dreadbeard's card game is won, his scene plays his last lines and starts the outro, which sets the cast down on the start island and ends the level into the hub's stage the village opens, with the completion screen of 205's objectives and finds, FMV04, the story save carried with 205 done and its ship part, once collected, hung at the hub.

#### Scenario: From the last fight to the hub
- **WHEN** a hero on a save past 201 beats Setup_005 and wins Dreadbeard's game
- **THEN** the outro plays, the completion screen shows 205's counts, and the hub stands at count 4 with 205's masthead hung and Flynn offering 208

### Requirement: A level's sky stays about the eye
A level's sky SHALL draw through the view with its translation taken out, its coordinates metres from the eye wherever the camera stands: in the first capture chapter 1's 14 sky draws hold 0, 0, -0.2, 0 in the matrix's last column where every other static draw holds the eye's 37.58, -14.97, 114.07, 114.17.

#### Scenario: Past the dome
- **WHEN** the camera stands further from the level's origin than its dome reaches, as on level 214's second and third islands, 750-830 m out of a dome reaching 585 m
- **THEN** the sky fills the view behind the level, with no black past it

### Requirement: A level's sky glows in its own order
Where a level's sky layers glow, the TV SHALL lay their glow in the order the sky's layers draw, after the level's colour and before any other part's glow, so a held view draws the same glow whatever order its parts reach the renderer in or wherever the camera stands: by their depth alone, 30 % of level 214's held cloud sea came out up to 17 levels apart on two builds that drew nothing else differently.

#### Scenario: Level 214's cloud sea held
- **WHEN** level 214 is held at one view on two builds that differ in nothing drawn
- **THEN** both draw the same frame

### Requirement: A camera's rig holds its last clip
A camera's rig SHALL hold the pose its last clip reached once none plays, what hangs on it staying there, rather than looping its first shot under them: looped, level 201's pod flew 200 m back for 58 steps and 214's ship swept through the sail's last shot every 3.13 s.

#### Scenario: Level 201's pod lands
- **WHEN** the pod's last shot has played and the scene lets the player go
- **THEN** he is let go where the pod stands on the dock, with no jump onto his path

#### Scenario: A skipped intro's pod keeps its parts
- **WHEN** an intro is skipped with no rig left posed and its pod stays where it stood
- **THEN** the pod's base, plank, propeller and wheel ride it there, never the camera's eye (levels 205 and 208, AS.702)

#### Scenario: A skipped intro lands its pod
- **WHEN** an intro whose pod hangs on its animator camera rig is skipped
- **THEN** the rig holds its last clip's end and the pod stands where the intro played to its end leaves it, not in the air where the skip found it (level 208, AS.707)

#### Scenario: A cut between two shots
- **WHEN** a shot's new rig is made and isn't drawn yet
- **THEN** the view and what hangs on the rig stay where the last rig left them until it's posed, and no frame stands at the rig's origin

### Requirement: A Giant's chain pull brings its island in
A chain pull's chain SHALL be drawn and posed by the clips its peg plays on it, what hangs on its node riding it, and SHALL hold its pull clip's end once none plays: level 205's galleon comes in from 438 ft out to 141.7 ft of the peg for a Giant's mash, inside the 145 ft Cali waits on, and stays there (headless, 2026-11-15). A hero who isn't a Giant SHALL get the level's need-a-Giant hint and pull nothing.

#### Scenario: Tree Rex at 205's peg
- **WHEN** a Giant takes the chain at △ and mashes until the pull plays
- **THEN** the galleon comes within 145 ft of the peg and stays, and Cali goes on

#### Scenario: Eruptor at 205's peg
- **WHEN** a hero who isn't a Giant presses △ and mashes there
- **THEN** the need-a-Giant hint stays up and the galleon doesn't move

### Requirement: A Giant's push topples a statue and lifts a boulder
A pushable statue SHALL prompt a Giant within 40 ft, fall for his tap and mash, take its box away and open the way to the chest behind it (208, 203, 214, headless 2026-12-14). A Titan boulder SHALL be lifted and thrown by a Giant's tap and mash, clearing what it stood in. A hero who isn't a Giant SHALL get no prompt from either, and both SHALL stand.

#### Scenario: Ninjini down to 208's yard chest
- **WHEN** a Giant throws the boulder at the terrace's gap, drops to the yard and pushes the statue
- **THEN** it falls clear, the chest pays, and pad (1) throws him back to the terrace

#### Scenario: Eruptor at 208's boulder
- **WHEN** a hero who isn't a Giant presses △ at the boulder in the terrace's gap
- **THEN** it stays where it stands, he stays on the terrace and walks away

### Requirement: Level 205's galleon cannon blows the gate
On the galleon pulled in, any hero SHALL board by the deck, set Cali's pan to the gate off at her trigger there and fire the cannon with △; its ball SHALL fly over the bluff into the gate's blocker, and the gate's controller SHALL blow the gate into its pieces and break its padlock and chains. Setup_003's last three SHALL then walk through to their markers, and beaten, its controller SHALL go, nothing stopped (headless, 2026-11-15).

#### Scenario: Tree Rex fires the galleon's cannon
- **WHEN** a hero aboard the docked galleon presses △ by its cannon
- **THEN** Cali's `pan done` is set, the gate and its padlock go, and Setup_003's last three come through it into the yard

### Requirement: Level 205's way on to Setup_004's end
Past the blown gate, level 205's push cannon SHALL break the wall before the turntable's lever, the turntable SHALL hold it short until the lever turns it 90°, and pushed over it the cannon SHALL break the jailed pirate's cell; his card game won, the gate's pirate SHALL walk a hero through his gate into Setup_004, whose fights and three-block bridge run to its controller's end (headless step 50,019 of a walk from the hand-over, the game stood in won).

#### Scenario: The cannon, the cell and the gate
- **WHEN** a hero past the blown gate fires the push cannon west into the lever's wall, pulls the lever, fires the cannon east into the cell and wins the jailed pirate's game
- **THEN** the gate's pirate opens his gate, and Setup_004's fights and its bridge run to its controller's end with nothing stopped

### Requirement: Level 205's doors, shop and undead area run
Level 205's monster doors SHALL stand as both their leaves; its shop SHALL wake its shopkeeper, his counter and a button that, stood on, takes the spike post off the key door's house; T-Bone's undead area SHALL start its puzzle's blocks sunk and raise one by its button, its jump pads SHALL throw a hero up the hill and its top teleporter SHALL send him to the town.

#### Scenario: The shop's button
- **WHEN** a hero comes into the shop under the town and stands on its button
- **THEN** the spike post before the key door's house is taken off, nothing stopped

### Requirement: The hub stands at the story's every point
A hub stage SHALL show what the adventures done open, by what the host's save holds or the last level just finished: its count, its sky and zone, its people and removals and the next chapter Flynn offers. A level end just finished SHALL bring its first-visit scenes, a story movie among them played full screen, and its intro SHALL hand the hero over where every stage does, nothing stopped.

#### Scenario: A save after level 201
- **WHEN** a profile whose save has level 201 done resumes
- **THEN** hub stage 1 stands at count 3 in zone 205 under its sky, and Flynn's Yes takes the hero to level 205, not 201 again

#### Scenario: Straight from level 201
- **WHEN** level 201's end brings the hero to the hub
- **THEN** the Hermit's scene plays through its movie, the hero handed over on the main deck

### Requirement: A level's zone lights it
From a level's first step the TV SHALL light and fog it by the atmospheric zone its scripts have it in, blending over a transition at no more than 8 points of its way with no frame past 20 ms of its own, and SHALL tint its unfogged sky by the share its start's zone sets up of the sky colour the transition slides, 128 drawing it as it is. A zone whose fog the TV can't draw, or that the level's part doesn't hold, SHALL leave the level as it was, named in the report.

#### Scenario: Level 214 from its start
- **WHEN** level 214's scripts switch from the start's zone to their own in their first steps
- **THEN** the level draws with that zone's far fog, not the start zone's

#### Scenario: Into the cave
- **WHEN** the hero walks into chapter 1's cave
- **THEN** the room's zone lights it from under the darkness, and the exterior's lights it again once he's out, no frame of either transition past 20 ms

#### Scenario: A start zone asking a share of the sky
- **WHEN** level 206, whose start zone asks the sky dome take all of its fog, is asked for
- **THEN** it loads, its dusk dome drawn whole as the original's opening shows it, its zone's 128 grey the neutral tint, and nothing is refused for the share

#### Scenario: Chapter 1's sky through a timed switch
- **WHEN** chapter 1's scripts switch over time to a zone asking a share of the sky's fog
- **THEN** the sky keeps the start zone's share, none, untinted, only its colour following the zone

### Requirement: A carried bomb shows its count
Each count of a carried bomb SHALL show as its number over the bomb, from the disc's own font, sliding up and fading out over the 2 s its timer stands, a new number at each count until it bursts.

#### Scenario: Carrying the first bomb
- **WHEN** the hero takes the first spawner's bomb
- **THEN** 11 shows over it, then each count down to 1 a count every 1.1 s, each rising and fading, none left once the last timer is gone

### Requirement: A scene keeps the hero's figure
While a scene keeps the portal, the hero's figure lifted SHALL leave him in it: the level holds behind a screen naming him within 1.5 s, frozen, until his figure is back in any slot, and carries on. A character that walks placed instead SHALL let the scene run on with him and come in as the scene lets go, at the latest 60 s of play on. A scene that lets switching through SHALL swap as any other moment does.

#### Scenario: Lifted in the cave's fade and put back
- **WHEN** the hero's figure is lifted while the cave's darkness takes him in, then placed in another slot
- **THEN** the level holds behind the screen naming him with nothing moving, the phone shows the slot empty, and the fade carries on from where it held with him in it

#### Scenario: Lifted in the fade with another placed
- **WHEN** the hero's figure is lifted in the fade and another character is placed
- **THEN** the fade plays on and lands him in the room, then the other arrives and comes in where he stood

#### Scenario: Lifted in Norticus' scene
- **WHEN** the hero's figure is lifted in Norticus' scene, which lets switching through
- **THEN** he comes off, the level holds behind the call for a Skylander, and the next placed comes in with the scene playing on to its end

### Requirement: Reflections the scene leaves off
A material leaving reflections to the scene SHALL draw with them off while the level places no planar reflection, as the original's scene does; a material asking for them in its own bits SHALL be refused by name.

#### Scenario: The ship's deck
- **WHEN** level 214 or a hub stage draws the ship's deck decal
- **THEN** it draws from its own textures, tint and blend, unrefused, with no reflection

### Requirement: An elemental area opens for its element
A level's elemental wall SHALL stand solid until a hero of its element comes within 20 ft of one of its nodes, then go for good with what it holds shut, the unlock counted. Any hero SHALL walk an area's ground once its wall is gone. On his own element's ground a hero SHALL mend 5 health every 4 s, the first 2 s on; on another's nothing SHALL happen to him.

#### Scenario: Another element at the wall
- **WHEN** a hero of another element walks at a wall
- **THEN** it rises as he nears, shows its hint, and stops him, however long he pushes

#### Scenario: A swap inside an open area
- **WHEN** a hero of a wall's element has taken it down, gone in and been swapped off the portal for a hero of another element
- **THEN** the next hero walks and rides the area's pads out as he came, the wall gone for the rest of the run

#### Scenario: The story past a wall
- **WHEN** chapter 1 or level 214 is played by a hero no wall opens for
- **THEN** every wall stays shut and the level plays to its end

#### Scenario: Out of level 201's life area
- **WHEN** a hero steps onto the life area's teleporter by its hat box
- **THEN** he's carried back to its end by the first bridge

### Requirement: A hero stands on what the scripts lay
Anything a level's scripts make whose collision is a shape, solid to actors and a surface for them (a rope bridge's planks, a vine bridge, a landing pod, a turret's 26 ft ball) SHALL stand in the world where its scripts leave it, so a hero stands on it and is stopped by it, with no level naming it; once its scripts let it go it SHALL fall by its own gravity, taking with it whoever stood on it. What a hero's own attacks throw never stands so.

#### Scenario: Level 201's rope bridge
- **WHEN** a hero is set down halfway along the rope bridge over level 201's channel
- **THEN** he stands on its planks 10 m above the channel and walks on along them

#### Scenario: Level 201's first vine bridge
- **WHEN** a Life hero walks through level 201's life wall onto its first bridge's switch
- **THEN** the bridge grows across the gap and he walks over it to the far side

#### Scenario: Level 201's later vine bridges
- **WHEN** a hero steps onto each later switch of level 201's life area, its island's fight over
- **THEN** each bridge grows across its gap and he walks over it, never falling

#### Scenario: Level 214's turrets
- **WHEN** a hero walks at either of the third island's turrets from any side
- **THEN** he stops 4.8 m from its middle, against its base's rim, and gets in from there

### Requirement: Level 214's earth area plays through
Past level 214's earth wall a Giant's attacks SHALL break the super hard rocks, the area's bomb SHALL be taken, carried and thrown to break the rocks where it bursts, its mining pick SHALL be taken by any hero and struck at a rock with the tap to break it a size a strike, and its key SHALL open its door on the hat box, which mashed open SHALL give its hat: Crusher's way breaks 23 of the area's 36 rocks on the disc.

#### Scenario: Crusher through the earth area
- **WHEN** Crusher walks in past the wall
- **THEN** his attacks, the area's bomb and its key take him to the hat box, which gives its hat

### Requirement: What hangs on someone taken off
When a level's scripts take off an actor something hangs on, a hat, a tool, a lid or an effect, the TV SHALL draw nothing of what hangs on him, nor of what hangs on that, while he's off, and SHALL draw it on him again if he's put back; a camera shot's rig taken off at its end leaves what rode it drawn where it stands. Chapter 1's outro takes its three Mabu off with their beanies 2.2 m up on them.

#### Scenario: Chapter 1's outro
- **WHEN** chapter 1's outro ends and takes its three Mabu off
- **THEN** none of their three beanies hangs 2.2 m up over where they stood behind the completion screen

#### Scenario: A bomb thrown
- **WHEN** a hero throws level 214's workshop bomb at its wall and it bursts
- **THEN** nothing of the bomb stays drawn where it was

#### Scenario: The sail's ship on the second island
- **WHEN** level 214's sail sets its ship on the second island's dock and its last shot's rig is taken off
- **THEN** the ship stays drawn there with Flynn on its deck

### Requirement: A ship's parts ride it
What hangs on an actor itself SHALL draw under that actor's turn, its own on top, unless a script wrote its turn while it hangs (a talk button faced to the camera); what hangs on an unposed model's node SHALL stand where the model's whole turn puts it, so a ship's parts (0.000 m off its frame headless) and the people on its deck stay on it as it flies and docks. A landing pod's own script SHALL make its base, plank, propeller and wheel where an intro flies it.

#### Scenario: Level 214's intro
- **WHEN** the intro flies the ship in and docks it
- **THEN** every part it carries draws within 5 cm of where the hull's frame puts it, and Flynn's and Cali's feet stand on its deck

#### Scenario: Level 201's intro
- **WHEN** the intro flies the landing pod in
- **THEN** its base, plank, propeller and wheel fly with it and Flynn and Cali stand on its base

### Requirement: A person rests on its own idle
A level's people SHALL stand at rest on the idle their model plays, never in their bind pose. Where that idle is a set of clips the original picks among, the TV SHALL play the set's clips: level 214's Rob in the workshop and the card pirate in the pub rest on their three idles.

#### Scenario: Level 214's rooms' talkers
- **WHEN** a hero walks into the workshop or the pub and talks to Rob or the card pirate
- **THEN** each stands on his idles, arms at his sides, at rest and while he talks

### Requirement: A scene's people play what their scenes ask
When a scene or a person's own script plays a clip on a person, the TV SHALL play that clip from its start, going round past its end where its palette entry marks it looping (an idle, a talk, a flight), one whole clip on a person at a time, the person a placement of the level's own file or a clone the scene makes alike: Flynn's flight idle goes round 6 times through 214's intro, hub Cali's talk runs 15.7 s.

#### Scenario: Flynn's flight in level 214's intro
- **WHEN** level 214's intro flies Flynn in on the ship
- **THEN** his flight idle goes round through the flight, never his standing idle in the air

#### Scenario: Cali's talk on the hub
- **WHEN** a player talks to Cali on hub stage 1 and her intro plays
- **THEN** her talk plays on her through the talk, round past its 7 s

### Requirement: A scene's jump flies to its landing
When a scene jumps one of a level's people to a waypoint, the TV SHALL fly him on the jump's own arc, up and then down under his gravity through whatever is in the way until his landing's height, then bring him down on the ground there, never under it: level 201's practice pit's last scene jumps Brock off the yard to the landing 3.4 m below.

#### Scenario: Brock's jump
- **WHEN** level 201's practice pit's last scene jumps Brock off the yard
- **THEN** he rises 6.7 m over the yard and comes down on the ground within 0.5 m of his landing

### Requirement: A hero flinches when he's hit
When a hit hurts a hero, the TV SHALL play his own hurt on him over his walk: where his hurt is a set of clips the original picks among, the set's first (Eruptor's 0.67 s), a Giant his one (Crusher's 0.43 s). The hurt SHALL hold him no longer than the hit's push: walking on the stick, he walks at its speed again 0.28 s after a Chompy's bite, his hurt still playing.

#### Scenario: A Chompy bites Eruptor
- **WHEN** a Chompy bites Eruptor at level 1 in chapter 1's first fight as he walks at it
- **THEN** he flinches for 0.64 s, and walks on under the flinch once the bite's push is over

### Requirement: A person moves and turns on its own walk, run and idle
When a person's script moves it or turns it naming its own walk, run or idle as the clip to play on the way, the TV SHALL play that clip on it: level 205's town Cali walks to her place on her walk (135 of her 146 moving steps headless, where she slid on her talk before) and the gate's pirate stands on his idle once at his gate, where his run played on for about 4,500 steps.

#### Scenario: Level 205's gate pirate at his gate
- **WHEN** the gate's pirate runs to his gate in his intro and turns to the hero
- **THEN** he stands on his idle facing where the hero stood, his run ended

#### Scenario: Level 205's town Cali walks to her place
- **WHEN** her script walks her to her place by the town's mechanic
- **THEN** her walk plays while she moves and her talk once she's there

### Requirement: A scene's actor walks against the level
When a scene walks one of a level's actors whose solid meets the level, the TV SHALL walk it as it walks a creature: a wall stops it and it stands on the ground, coming down off an edge by its gravity. Level 214's key, whose script takes its solid and its fall away, SHALL float 15-16 ft over its taker's ground beside him until the locked door takes it to its lock and off.

#### Scenario: Level 214's first key
- **WHEN** the hero takes level 214's first key and walks it up to the locked door
- **THEN** it floats over him all the way, and once the door opens nothing of it is left

### Requirement: Level 201's life area plays on past its ambush
Past the life island's ambush a hero SHALL walk level 201's life area on foot as the original lays it out: its west island's two push blocks pushed into their ends side by side, a step up to the third bridge's switch; the plateau's bomb thrown at the eyeball across the gap drops the timed door below for 6 s; the valley's jump pad lifts him to the hat box's ground. Its wall SHALL stand to all but a Giant's attacks and a bomb; past it the teleporter carries him back by the first bridge.

#### Scenario: A hero who isn't a Giant
- **WHEN** a Life hero who isn't a Giant walks the life area on from its second bridge
- **THEN** every bridge grows from its switch and carries him, the hat box's wall stops him, and he walks back out over the second and first bridges

#### Scenario: A Giant
- **WHEN** Tree Rex walks the life area on from its second bridge
- **THEN** his attacks take the wall, he mashes the hat box open and the teleporter carries him to its end by the first bridge, which he walks back over

### Requirement: The level rests while the game is paused
While the original's pause holds the game with the portal's own pause unmarked (a level end's sequencing, a scene's movie, a legendary treasure's report, a question asking for a screen), every creature, clone and hero SHALL stand still, its scripts let rest and its animations held; the screens, the music where the pause asks for its sound, the game's own systems, whatever made the pause and what it takes control of SHALL run on, and once it's lifted each SHALL go on where it was.

#### Scenario: Under a completion screen
- **WHEN** level 214's completion screen shows with an Elf Lobber awake and his arrows in the air
- **THEN** nothing in the level moves or plays on until the continue, and the sequencing goes on to the hub as before

#### Scenario: Cali's yes
- **WHEN** a kid answers yes to Cali's challenge question on the hub
- **THEN** the level rests a step while she waits on her challenges' screen and goes on after it

#### Scenario: A legendary treasure's report
- **WHEN** a hero collects chapter 1's Eagle Paint
- **THEN** the level rests the 2.7 s its report shows, the treasure and its report running on, and once the report is gone the stick walks him again

### Requirement: Level 201's arena's commander
Level 201's arena SHALL have its commander, Brock as his own heavy elf in his hat, stand on his podium 12 m over the floor through every wave, out of their fight, and once the last wave's scene ends come down his own path to the floor within 3 s, where his reveal plays and he is fought until beaten; every other foe of the battle SHALL end its leap in on the floor.

#### Scenario: The arena's battle
- **WHEN** a hero fights the arena's waves on its floor
- **THEN** Brock stands within 0.02 m of his podium 12.2 m up until Brock's battle scene, is on the floor 1.2 m from his path's foot 2.2 s after it with his reveal, is fought from his 136 to beaten, and the outro plays

### Requirement: Level 201's life island's ambush
On level 201's life island past its first vine bridge, three evil Stealth Elves SHALL be summoned through the portal's entry beam and fight the hero on Stealth Elf's own attacks, driven by their own AI, each fought until beaten; the three beaten, the battle SHALL end within 4 s and open the second vine bridge's switch.

#### Scenario: The ambush
- **WHEN** a hero walks onto the life island's arena
- **THEN** three evil Stealth Elves come in through the beam within 10 s, rush and hurt him, are beaten one by one, the battle ends 3.8 s after the last, and the second bridge grows from its switch after

### Requirement: Level 201's side blocks dam its channel
On level 201 a push SHALL move a block one width (15 ft) along its track and stop; a hero holding on pushes again once it rests. Block 7, pushed east off the west plateau, SHALL drop into the channel's west half; the top block, pushed south into its lane, then east, SHALL go onto block 7 and over into the channel's east half, where its landing and the activator wake the two blocks there, the dam he crosses.

#### Scenario: A kid's held pushes
- **WHEN** a hero holds the stick into each block until it moves and a moment past, the top block east until it lands
- **THEN** it lands in the channel beside block 7, the dam's two blocks wake, and he walks over them without dropping into the channel

#### Scenario: Pushed out of order
- **WHEN** a hero pushes the top block into its lane before block 7 is down
- **THEN** neither goes east, a push north from the plateau south of the lane takes the top block back a span, and the pushes in order then make the dam

### Requirement: A lobber's volley falls, burns and goes
An Elf Lobber's volley SHALL be three arrows, one at its target and two up to 20 ft off it. Each SHALL hang 80 ft over a reticle shrinking on the ground under it, drop after 0.2-0.8 s, land, burn the ground (a wall of fire gone half a second on), hurt each foe within 6 ft of it with fire and be gone 1.5 s after it lands; one aimed over nothing SHALL fall out of the level. None SHALL stay where it landed.

#### Scenario: A hero standing under a volley
- **WHEN** an Elf Lobber looses volleys at a hero standing still
- **THEN** each first arrow falls from 80 ft over his feet, lands there and hurts him, and every arrow is gone 1.5 s after it lands

### Requirement: A pickup's box says what it waits on
While a pickup's scripts hold the level on their collected box (level 214's ship parts), the TV SHALL show the box's title, the item's name and its Continue prompt over the held level, and the hold SHALL end where the scripts' own wait ends: a joined player's fresh accept press, with no timer of its own.

#### Scenario: A ship part picked up
- **WHEN** a hero reaches one of level 214's ship parts and nothing is pressed
- **THEN** the box shows the part's name about 3.2 s after it takes him and stays until South is pressed, then goes with the part

### Requirement: A yes to a screen the TV lacks is logged
A yes on the hub to a screen the TV hasn't built (the Heroic Challenges, the stores, the arenas, the card game) SHALL end the talk with nothing on the screen and write one log line naming what isn't built.

#### Scenario: Cali's Heroic Challenges
- **WHEN** a player answers yes to Cali's challenge question
- **THEN** the talk ends and the log names the Heroic Challenges as not built, once

### Requirement: A hero draws as his scripts show him
A joined hero SHALL be drawn nowhere while his tint's alpha is 0 and at that alpha otherwise, never in its colour, and each part he carries SHALL draw once: the clone his scripts hang, never also the part the extract lists for a fresh figure. His drawn model SHALL take each axis of his scale; his solid stays uniform. His replace colour SHALL cover him and what hangs on him by its percent: a hit's red, 100 to 0 over 12 steps, and his death's element colour.

#### Scenario: Ninjini's bottle
- **WHEN** Ninjini goes into her bottle
- **THEN** her body squeezes, is drawn nowhere while the bottle stands for her, and is drawn again once she's out, the bottle drawn once throughout

#### Scenario: A hero beaten
- **WHEN** a beaten hero's death slides his tint's alpha to 0
- **THEN** his body fades step by step with it and is gone once it reaches 0

#### Scenario: A bitten hero's flash
- **WHEN** a bite on him writes red at 100 percent and slides it to 0 over 0.2 s
- **THEN** he draws covered in red by that percent each step

#### Scenario: A beaten hero's wash
- **WHEN** his death writes his element's colour and its percent on him and what hangs on him
- **THEN** each draws covered by that colour by that percent, step by step, and his glow goes while he fades

#### Scenario: Chop Chop's sword
- **WHEN** Chop Chop swings
- **THEN** one sword and one shield draw on every frame

#### Scenario: Stealth Elf's stealth
- **WHEN** Stealth Elf goes unseen with her second action
- **THEN** she and her knives are drawn nowhere until her scripts' stealth runs out, and drawn again after

### Requirement: A creature turned and moved from itself runs on
When a creature's script turns it and moves it from its own place on one step, the TV SHALL run it on along that facing and never end the move; moved from itself with no turn that step, it SHALL stand. An idle Chompy turned 3 degrees a step SHALL run a ring about 3.9 m across round its own spot at its run's speed, a lap every 2 s, never leaving its ground.

#### Scenario: An idle Chompy
- **WHEN** an idle Chompy's script turns it a few degrees and moves it from itself each step
- **THEN** it runs round where it stands, its run's clip playing, and never stands still facing one way

### Requirement: A chasing creature walks round a wall to the hero
A creature whose script chases a hero and that stands pressed 2 s with no straight line to him SHALL walk a way round over walkable ground, never through a shut gate or off a drop it can't walk, and a creature with a clear line SHALL move as it did before. No step SHALL pay more than about 1 ms for the search: 203's Chompies came round the stairs' wall and bit after 891 steps, and no search step on 201-214 passed about 1 ms.

#### Scenario: 203's stairs' wall
- **WHEN** the hero stands behind the stairs' wall as Setup_009's Chompies land
- **THEN** a Chompy walks round the wall's south end and bites him

### Requirement: A replace colour mixes on stored values
A replace colour SHALL be mixed over a part's shaded colour as the original's effect mixes it, on stored values: the shaded colour taken out of linear light to stored, lerped toward the replace colour as stored by its amount, and taken back. At amount 0 the colour SHALL be unchanged and at full it SHALL be the replace colour.

#### Scenario: A quarter wash on a dark body
- **WHEN** a body stored at 0.15 grey is washed fire orange at 25 percent
- **THEN** its red reads about 0.36 stored, not the 0.54 a mix in linear light gives

### Requirement: A creature's replace colour is drawn
A drawn creature and a drawn clone SHALL take their own replace colour by its percent, as a joined hero does: a hit's red flash on a bitten Chompy or elf, a kill's white, a Chompy's armour flashing as it's bitten. Drawing it SHALL change nothing the scripts read.

#### Scenario: A bitten Chompy
- **WHEN** a hit writes red at 100 percent on a Chompy and slides it to 0 over 0.2 s
- **THEN** the Chompy flashes red and fades back to its own colours over those steps

### Requirement: A level material's tint track plays
A level material's tint track SHALL move its material tint through its keys from the moment the level shows, its keys at 60 frames a second times its rate and straight between them: style 0 starting again past its last key, style 1 coming back through them, another style holding its first key. Under reduced motion it SHALL hold its first key.

#### Scenario: The stove's fire
- **WHEN** 214's stove beam has run a second past its track's last key with style 1
- **THEN** its tint comes back through the keys it passed, with no snap to the first

### Requirement: A placement's replace colour is drawn
A drawn placement SHALL take its own replace colour by its percent on its parts, as a creature does, and its tint as a clone's is laid: its colour on its parts, an alpha under 255 fading them, at 0 not drawn. A breakable's flash as it's hit; a sky dome cross-fading at a post.

#### Scenario: A placement washed then clear
- **WHEN** a placement's scripts write red at 75 percent, then 0
- **THEN** its parts draw washed red at 75, then as their model's own

#### Scenario: A placement tinted and faded
- **WHEN** a placement's scripts leave its tint dark grey, then set its alpha to 200
- **THEN** its parts draw darkened, then darkened and see-through

### Requirement: The drained world is drawn
The level's view SHALL be drawn drained toward grey by the viewport's black and white effect's level, 0 in full colour to 100 grey, each frame as the scripts leave it (210's set-down at 60 measured at 0.40 of full colour's spread on the Mac); a level that never sets it SHALL draw as without the effect. Ours, unread against the original: a linear blend toward luma, and the HUD and join code left in colour.

#### Scenario: Level 210's flat world and its first post
- **WHEN** level 210's opening sets the drain to 60 and the first post's scene lowers it
- **THEN** the view draws 60 percent grey, then 30, then in full colour, with the HUD in colour throughout

### Requirement: A level's lightning draws to its target
A level's own emitter whose generator is a lightning SHALL be drawn as a strip from its generator to the target its clone's scripts set (`lightningfields.target`), at the width and tint they set or else its file's, its texture repeating along it; with none set it SHALL end where the level's file places its emitter, unless that is the origin or the clone's own place. Level 208's reflect beams are these.

#### Scenario: The first beam puzzle's two beams
- **WHEN** level 208's first reflect start is powered and the pivot's target is lit
- **THEN** a beam runs from the start to the pivot and one from the pivot along its facing, each turn of the switch moving the second, until it reaches the ice block (headless as the block first melts: 10.4 m and 11.0 m, both 1.1 m wide)

#### Scenario: Flynn's departure for 205
- **WHEN** the hub's departure for 205 clones its sky and strike bolts, neither given an end
- **THEN** each runs to its emitter's file place on the ship, lit 4 steps until the scripts blank its tint, and is taken off 30 steps after it was made (TV, every frame kept: sky 6929-6932, strike 6988-6991)

### Requirement: A hero's lightning draws to its target
A spawn archive's emitter whose generator is a lightning (a hero's attack, the level-up's) SHALL draw as a level's does, to the end its clone's scripts set, an actor or an actor's attach node, where that actor stands as it's drawn that frame; with none set it SHALL draw nothing, unless its scripts froze it once drawn: then it SHALL keep its last shape while its clone stands. Its pieces SHALL be the count its scripts write, its colour at a sprite's strength.

#### Scenario: Lightning Rod's thrown bolt
- **WHEN** Lightning Rod throws his bolt
- **THEN** a lightning runs along the projectile from node to node as it flies, and a streak from where it left his hand to the projectile

#### Scenario: Cynder's breath held
- **WHEN** Cynder breathes at 213's anchor A with the attack held
- **THEN** strips are drawn on every step of the hold, each set lit 2 steps then frozen and faded out over 0.05 s while the next is built, each strip in pieces by its length (headless: 1-12 against her file's 15)

### Requirement: A cutscene's screen fade draws
A cutscene's fade (`Cutscene Camera - FX - Fade Out/In`) SHALL draw over the level and its HUD as one full-screen colour at the colour and alpha its sprite holds, the strongest of the steps since the last frame, so a fade that lives a step shows on a frame. No fade SHALL show once its cutscene is over: each intro played or skipped under a fade, and chapter 1's posts and outro, read clear from their scene's end on.

#### Scenario: Flynn's bolts flash the screen
- **WHEN** the hub's departure for 205 makes its sky bolt, then its strike
- **THEN** the screen whites at alpha 100 for 3 steps, then at alpha 200 for 4 (headless 3230-3232 and 3289-3292; TV 6358-6360 and 6417-6420)

### Requirement: A level's intro opens on black
A level whose intro the TV holds for its hero SHALL show no frame of the bare level before the intro's scene: from the hold until the scripts' first fade, the screen SHALL be the intro's opening black while a hero is in or on his way, as the original's intro goes at the level's start and its first step cuts to black. A hero whose scripts are off SHALL see the level.

#### Scenario: A level change into an intro
- **WHEN** the hero is carried from one level into the next, whose intro waits for his entry beam
- **THEN** the screen is black from the new level's first frame and the intro clears it over its own fade

### Requirement: A turn a script writes on a node-hung piece holds
What hangs on a node SHALL draw each axis a script wrote, by an absolute or a relative facing, tilt or roll, as written, and the rest as the node turns: Sprocket's turret top turns with the stick on the TV (343, then 285 after the stick right and 99 after left, where it read 0 throughout), level 214's turret hatch holds its 90 degree turn where it took its node's 351, and a turret's ball keeps the aim its script writes each step.

#### Scenario: Sprocket's turret
- **WHEN** she is seated and the stick is held right, then left
- **THEN** the turret's top reads and draws a new facing after each, the node under it unchanged

### Requirement: A blade mark tilts with its stone
What hangs on a tilted or rolled node with its facing alone written SHALL draw that facing as a turn in the node's own plane: a card stone's blade marks, each turned to its edge, lie on the raised stone's edges at every facing, not out of its plane. A level node, or other axes written, draws as before. On the TV a raised stone's marks lie within 5.9 degrees of it (its node's sway) and a lifted stone's two marks 0.00 degrees apart, where the side marks stood 37-41 degrees out of plane before.

#### Scenario: A raised stone in the hand
- **WHEN** a stone with marks on its top and left edges is raised and tilted toward the camera
- **THEN** both marks tilt with it and stay on their edges

### Requirement: A speaker's mouth moves with his line
While a voice line whose sound carries a viseme stream plays on a drawn speaker whose model has a viseme set, the TV SHALL pose his mouth by the stream's weights at the line's time, muted or not, holding with a pause and closing when the line stops (its end, a scene's skip, the speaker taken off). A line out of `global.bld` moves the mouth as a level's own does (level 201's commander's first: 89 steps, his jaw turned on 77, up to 32 degrees).

#### Scenario: The arena's commander speaks
- **WHEN** level 201's arena commander says his first line on the TV, muted
- **THEN** his jaw turns through two or more of his shapes while it plays and stands still once it ends

### Requirement: A creature drawn big is solid at its own size once
A creature, clone or surface SHALL stand in the TV's world at its solid's size at its scale, once, whatever its drawing is scaled by, as the headless bench holds it. Level 201's 250 % wave life mage SHALL be 3.6 m across on the TV, not 9.1 m, and a 120 % elf 1.67 m, not 1.99 m.

#### Scenario: A melee hero closes on a casting mage
- **WHEN** Ninjini walks straight at a 250 % life mage casting by the arena's ring wall
- **THEN** she comes within her reach of it, about 4 m from its pivot, and her hits land

### Requirement: A lobber's sticky bomb blows up or is thrown back
A Pandoran lobber's bomb that meets a hero SHALL stick to him and blow up on its timer, hurting him and whoever stands within 10 ft by the lobber's own damage, unless he shakes it off by the gesture its prompt asks, when it SHALL be thrown back at a foe in front of him. Level 203's lobber on its ledge past the lower gate is beaten that way from the trench below it.

#### Scenario: Eruptor opens 203's lower gate from the trench
- **WHEN** Eruptor stands at the trench's end under the lobber's ledge, lets one bomb blow and mashes the top face button while the next is on him
- **THEN** the first takes 55-62 off him, the second kills the lobber and the gate lowers its spikes

### Requirement: A hero's join waits out the game's pause
While the original's pause holds the game with the portal's own pause unmarked, a hero coming in (a card game's give-back, a figure put back) SHALL neither load his scripts nor enter until the pause lifts, then join where he stood; with no hero in, the portal SHALL call for a Skylander. Hex given back under a won game's loot report waits 98 steps, joins and walks 16.72 m; all 48 heroes do.

#### Scenario: Given back under the loot report
- **WHEN** a won game gives Hex back and the loot report pauses the game before her join is asked
- **THEN** her join waits until the report is accepted, she joins where she stood and walks, and no alert draws over the report

### Requirement: A playtest's earlier reports show where they were made
In a test build, a capture SHALL be kept as a report, and a report on the hero's level within 8 m flat and 4 m up SHALL light a badge under the join code: check this when the session claims a fix the build carries, open otherwise, reported already when this build made it. A capture press near one SHALL show the nearest on the note prompt, answered cleared (gone on every build) or still an issue (quiet on this build). All cleared with nothing typed SHALL close the prompt and drop the capture.

#### Scenario: chotchki checks a fix on a later build
- **WHEN** he stands where he captured on an earlier build, the session's claim says fixed, and he presses capture and the top face button
- **THEN** the badge read check this before the press, his answer is a line in the flag folder's reviews, the prompt closes by itself and the badge is gone there after

#### Scenario: chotchki finds a report still wrong
- **WHEN** he answers still an issue on the card, types what it looks like now and saves
- **THEN** the prompt waits for him after the answer, and the capture kept names the report it follows

### Requirement: A scene's camera inside a hero doesn't draw him
Once a cutscene's or a talk's camera has stood inside a hero's reach (his solid's box, twice as wide) for a quarter second, the TV SHALL draw neither him nor what hangs on him until the camera leaves; the play camera SHALL never hide him. Headless, 205's card house talk hides a Giant 276 steps in one stretch; over 1.07 M steps of seven suites every hiding starts under a scene.

#### Scenario: Crusher at the card house's challenge
- **WHEN** Crusher stands on the player's mark as the card house pirate's talk takes the camera
- **THEN** a quarter second on none of Crusher is drawn, and he is drawn again the frame the talk's camera leaves him

### Requirement: The HUD's bars fill inside their borders
Each HUD bar's fill SHALL draw inside its gold border's rounded inside at every share, on the TV's sizes from 1920 to 3840 wide at scale factor 1 or 2: full and part full with round ends, and narrower than the bar is tall as a dot that wide (1 health of 460, 3 experience of 1,000).

#### Scenario: Nearly out of health
- **WHEN** the hero has 1 health of 460
- **THEN** the health bar's fill is a small dot at its left end and none of it draws over the gold border

### Requirement: A level's boss is fought to the level's end
A level's boss SHALL run on its own scripts from the trigger that starts it: its intro over the hero's move onto its arena, each phase's attacks and the place a hero's hits reach it, each change's scene, its death and the level's end its trigger waits on. An additive flinch SHALL leave the clip a boss holds through a phase playing, so what hangs on it stays where the phase put it.

#### Scenario: Level 203's drill boss
- **WHEN** a level-1 hero on level 203's boss floor runs out past each slam and hits the drill's dummies in each phase, his health written back to 270 below 90 by the test (12 times; the arena gives no food)
- **THEN** the boss goes through its three phases to its death, and the level ends to the hub

#### Scenario: Level 203's slam hidden behind a cover
- **WHEN** a hero stands behind the cover the slam's arrows point at, on its side away from where it lands, through two slams
- **THEN** neither the slam's shockwave nor any of its 279 rocks hurts him

### Requirement: A puzzle lock's board plays by turns and gravity
A lock puzzle SHALL play on the board its level defines, read at run time: the player turns the board a quarter turn left or right, and after each turn the gremlin falls along the new down until the cell before the first solid one, collecting every orb on his way. All orbs collected wins and rates the turns against the board's three counts; a quit leaves the lock standing. A board holding a piece the TV doesn't play SHALL quit at once.

#### Scenario: The hub's lock won in its fewest turns
- **WHEN** a kid talks to the game room's lock in a build that plays lock puzzles and turns the board the fewest times its orbs allow
- **THEN** the last orb rates his turns perfect, the lock bursts by its own script, the door opens and he walks on

#### Scenario: Quit at the board
- **WHEN** he backs out of the board
- **THEN** the board closes, the lock stands again with its talk back, and he walks away

### Requirement: A puzzle lock's teleporters carry the gremlin
A teleporter on a lock's board SHALL act as a piece he lands against: landing against one sends him into the other tile of its digit, and he falls on from there along the same down, so teleporters chain within one turn's fall. Orbs between the two are not collected. A fall that comes back to a cell it already rested in stops there. With it 14 of the disc's 26 boards play, 8 in exactly their own perfect count and none over it.

#### Scenario: Level 203's control-room lock won
- **WHEN** a kid at level 203's control-room door solves its board in a build that plays lock puzzles
- **THEN** the lock bursts, the spikes lower by their own scripts and he walks in to the room's button

### Requirement: A puzzle lock's board holds the level
A puzzle lock's board SHALL hold the level while it is up: from the lock's take of control to the board's end the players' minions and every enemy stand under designer control and nothing hurts its player (our stand-in: the original takes his figure off the field); its end lets them go and gives his own back. It opens only by the talk button, which also shakes off a sticky bomb, so a shake by a lock opens it. A board whose player falls quits; a figure lifted and put back keeps it.

#### Scenario: A board opened mid-fight
- **WHEN** a kid fighting Setup_008 on level 209's west ledge shakes a sticky bomb off by the fence lock and its board comes up
- **THEN** the foes stand still and nothing hurts him until he backs out, and the fight goes on after

#### Scenario: Attack mashed by a lock
- **WHEN** a kid mashes attack beside a lock
- **THEN** no board opens

### Requirement: A standing puzzle lock holds its doorway
A listed puzzle lock SHALL keep a hero out of what it guards until its board is won: its own volume, which its startup leaves meeting no actors but standing as a surface, is solid to a hero. A small hero stops about 5.2 to 5.4 m from the lock, a Giant about 6.6 m, both inside its talk's reach. A quit leaves it standing; a win's burst takes it away.

#### Scenario: The hub's game room
- **WHEN** a hero walks at the game room's door with its lock untouched or quit
- **THEN** he stops short of the door, and after a win he walks in

### Requirement: Every played level's jump pads
Every level the TV plays SHALL run its jump pads by their script, a pad no area names included: one a hero walks onto throws him along his facing at its own angle and speed onto ground he walks on from, and one a script takes off throws nobody till it's put back. On 209 the pad in the notch under Setup_007's ring is that notch's only way back up.

#### Scenario: The notch under Setup_007's ring
- **WHEN** a hero drops into the notch and walks onto its pad with the stick held west
- **THEN** it throws him back up onto the ring

### Requirement: Level 209's way past Setup_006
Past Setup_006 level 209 SHALL run on its scripts to the third war machine: the climb's timer door opens once its five eyes are shot inside one countdown each, Setup_007's three grunts fought down open spike gate (2), the lock on the tower past it is won on its board in a build that plays locks, and the area's controller plays the second dam's scene, takes the fences off and wakes the third machine.

#### Scenario: To the third machine
- **WHEN** a hero shoots the eyes up the climb, fights Setup_007 and wins the lock's board
- **THEN** the scene plays, the fences go and the third machine is woken, nothing stopping

### Requirement: Level 209's war machine bosses and third ride
Level 209 SHALL run its enemy war machines and third ride on their scripts: the second ride meets its boss and the third ride two more, each named in turn by the level's controller, each fighting only while named and opened to the machine's fist by each punch it winds up; the third machine, lost, rides again from its start with its bosses whole, and at its path's end sets him down by the vault on his feet.

#### Scenario: A kid's pad through the third ride
- **WHEN** he holds fire, punches what stands ahead and each boss's open wind-up
- **THEN** both bosses die and the machine sets him down by the vault, nothing stopping

### Requirement: Level 209's vault and its end
Level 209 SHALL run its vault area on its scripts from the third machine's set-down: the arrival, the coil, the hopping fences, Setup_008, the fence lock and the vault's lock, both boards played; the vault lock's win SHALL play the outro and its death scene to the level end, the completion screen and the hub's first stage at one more level done, Flynn then asking for the level after (headless on four streams from the level's start: the change at 77,848-79,051 steps, never fed).

#### Scenario: A kid from the set-down to the hub
- **WHEN** he works the coil, waits out each fence's beams, fights Setup_008 and wins both boards
- **THEN** the outro plays, the level ends to the hub with 209 saved done, nothing stopping

### Requirement: A hat box shows its hat at the reveal

A hat box's hat SHALL be linked with its level and joined when the box asks for it, so the box's clone of the hat is drawn on the hat's own model where and at the size the box's script moves it (50 to 200 %), and goes at the box's give, the box off 538-603 steps after it wakes. A box whose hat never joins SHALL still open and give, cloning nothing, its hero left walking.

#### Scenario: Opening a hat box

- **WHEN** a hero mashes a hat box open on any level a kid plays
- **THEN** the hat the box's number names rises out of the box, turns, and goes as the box gives it

### Requirement: A kid answers whether to wear a hat

A hat box's report SHALL show a Continue with the pad's button and pass on the kid's press, and its wear question SHALL be asked on the TV's yes-or-no modal and answered by the box's own page. A yes SHALL put the box's hat on his figure's saved values and hang it on his `hat` node at his size with its buffs on, through a swap, a new hero and a new level; a no SHALL leave him bare, the hat collected.

#### Scenario: Wearing a box's hat

- **WHEN** a kid passes a hat box's report and answers its question yes
- **THEN** the box's hat sits on his head, walks and fights with him, and its buffs are on his totals

#### Scenario: Leaving it off

- **WHEN** he answers no
- **THEN** he walks on bare and the hat is in the collection

### Requirement: A worn hat stays with his figure

A hat his figure wears SHALL be kept with that figure in guacamole's store, per profile per figure, and SHALL be on his head with its buffs from the first step of every join after, a new session's included, never another figure's or profile's hat even for a step. A reset figure and a figure the profile never hatted SHALL come in bare, and so SHALL a saved hat the disc has none for, nothing stopping.

#### Scenario: The next day

- **WHEN** a kid quits with a hat on and starts again on his profile
- **THEN** his figure comes in wearing it on the level his save resumes at

#### Scenario: Another kid's copy

- **WHEN** another profile puts the same figure down
- **THEN** it wears that profile's hat, or none

### Requirement: Level 210's opening and first stretch
Level 210 SHALL be open from the hub at six adventures done and SHALL run on its scripts from its opening to the terrace: the opening hands the hero over by the start on his feet, played (2,004 steps) or skipped by the top face (205); the first post's yes swaps the world real; Setup_001's scene plays at its trigger, its four Chompies and three trolls fought down end it, its exit scene plays and its pad takes him onto the terrace, 8,328-8,531 steps from the start, nothing stopping.

#### Scenario: From Flynn to the terrace
- **WHEN** a kid at six adventures done answers Flynn yes, talks to the first post, fights Setup_001 and rides its pad
- **THEN** he stands on the terrace, nothing stopped, and a quit there resumes at the hub
