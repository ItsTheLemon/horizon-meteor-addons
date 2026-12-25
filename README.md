<img src="icon.png" width="96" align="right" alt="">

# Meteor Addons for Horizon

**The best modules from eight Meteor Client addons in one mod: mace fighting, crystal PvP and everyday tools.**

This mod adds three tabs to the menu of [Meteor Client for Horizon](https://github.com/ItsTheLemon/horizon-meteor-client): **Mace**, **PvP** and **Utility**, with 35 modules, and a target display for the HUD. All of them were made by other people for Meteor on Fabric. Here they are rewritten for [Horizon](https://playhorizon.dev), the Rust rewrite of Minecraft: Java Edition.

**These are 1:1 ports, not lookalikes.** Every module is translated from the original addon's own source code, with the same settings and the same behavior. What still differs is listed under [Differences from the originals](#differences-from-the-originals).

![Smasher, Surround+, Auto Crystal+, Piston Crystal, Auto Farm and Hole Fill](screenshots/hero.gif)
*Smasher, Surround+, Auto Crystal+, Piston Crystal, Auto Farm and Hole Fill*

## Download

| Minecraft | Made for | Release | File | Needs Meteor Client |
| --- | --- | --- | --- | --- |
| **26.4.1** | Horizon Nightly 2026-12-25 (`0342a42`) | [1.0.0-h1](https://github.com/ItsTheLemon/horizon-meteor-addons/releases/tag/v1.0.0-h1) | [meteor_addons-1.0.0-h1.hmod](https://github.com/ItsTheLemon/horizon-meteor-addons/releases/download/v1.0.0-h1/meteor_addons-1.0.0-h1.hmod) | [26.3.55-horizon.4](https://github.com/ItsTheLemon/horizon-meteor-client/releases/tag/v26.3.55-horizon.4) |
| **26.4.1** | Horizon Nightly 2026-12-24 (`ee172b7`) | [1.0.0](https://github.com/ItsTheLemon/horizon-meteor-addons/releases/tag/v1.0.0) | [meteor_addons-1.0.0.hmod](https://github.com/ItsTheLemon/horizon-meteor-addons/releases/download/v1.0.0/meteor_addons-1.0.0.hmod) | [26.3.55-horizon.3](https://github.com/ItsTheLemon/horizon-meteor-client/releases/tag/v26.3.55-horizon.3) |
| **26.3** | Horizon Nightly 2026-12-20 (`c666da0`) | [1.0.0-26.3](https://github.com/ItsTheLemon/horizon-meteor-addons/releases/tag/v1.0.0-26.3) | [meteor_addons-1.0.0-26.3.hmod](https://github.com/ItsTheLemon/horizon-meteor-addons/releases/download/v1.0.0-26.3/meteor_addons-1.0.0-26.3.hmod) | [26.3.55-26.3-horizon.3](https://github.com/ItsTheLemon/horizon-meteor-client/releases/tag/v26.3.55-26.3-horizon.3) |

Pick the row for the Horizon build you play on. Each file works only on the build it names. **You need both files:** this mod and the Meteor Client from the same row. Older Meteor versions can't load addons.

**About the 26.3 files:** Horizon's launcher builds native mods only for the newest Nightlies, which are all Minecraft 26.4.1. The 26.3 files are for people who run their own developer build of Nightly 2026-12-20. With the normal launcher, take the 26.4.1 files.

## What you get

**Mace**

| Module | What it does | Made by |
| --- | --- | --- |
| [Smasher](#smasher) | Turns a normal mace hit into a smash from high up. | Quzr Addon, Qazr1234 |
| [Macemiss](#macemiss) | Goes to a target near you and smashes it by itself. | Quzr Addon, Qazr1234 |
| [Mace Combo](#mace-combo) | Keeps a mace combo going with wind charges. | Nora Tweaks, noramibu |
| [Wind Charge Jump](#wind-charge-jump) | Jumps for you when you throw a wind charge at your feet. | Nora Tweaks, noramibu |

**PvP**

| Module | What it does | Made by |
| --- | --- | --- |
| [Auto Crystal+](#auto-crystal) | Places and blows up end crystals. | BlackOut, OLEPOSSU and KassuK |
| [Piston Crystal](#piston-crystal) | Pushes a crystal into an enemy in a hole. | BlackOut, OLEPOSSU and KassuK |
| [Anchor Aura+](#anchor-aura) | Fights with respawn anchors. | BlackOut, OLEPOSSU and KassuK |
| [Surround+](#surround) | Walls in your legs with obsidian. | BlackOut, OLEPOSSU and KassuK |
| [Hole Fill Rewrite](#hole-fill-rewrite) | Fills the holes an enemy could hide in. | BlackOut, OLEPOSSU and KassuK |
| [Hole Snap](#hole-snap) | Pulls you into the nearest safe hole. | BlackOut, OLEPOSSU and KassuK |
| [Auto Mine](#auto-mine) | Breaks the blocks that protect an enemy. | BlackOut, OLEPOSSU and KassuK |
| [Auto Pearl](#auto-pearl) | Puts you inside a wall with an ender pearl. | BlackOut, OLEPOSSU and KassuK |
| [Aim Assist](#aim-assist) | Turns your view to a target. | Meteor Rejects, AntiCope |
| [Anti Bot](#anti-bot) | Ignores fake players. | Meteor Rejects, AntiCope |
| [Auto Pot](#auto-pot) | Drinks or throws healing potions when you are low. | Meteor Rejects, AntiCope |
| [Shield Bypass](#shield-bypass) | Hits around a raised shield. | Meteor Rejects, AntiCope |
| [Facing, Range, Raytrace, Rotate, Server, Swing](#shared-blackout-settings) | The settings all BlackOut modules share. | BlackOut, OLEPOSSU and KassuK |

**Utility**

| Module | What it does | Made by |
| --- | --- | --- |
| [Auto Farm](#auto-farm) | Runs a crop field for you. | Meteor Rejects, AntiCope |
| [Villager Roller](#villager-roller) | Rerolls a librarian until the book you want comes up. | Meteor Villager Roller, maxsuperman |
| [Auto Trade](#auto-trade) | Buys chosen offers from villagers. | Meteorist, zgoly |
| [Inventory Organizer](#inventory-organizer) | Keeps your items in fixed slots. | Meteorist, zgoly |
| [Auto Repair](#auto-repair) | Sends `/repair` when your gear is worn. | Meteorist, zgoly |
| [Auto Log+](#auto-log) | Leaves the server when something you chose happens. | Numby Hack, cqb13 |
| [Safety Net](#safety-net) | Catches you when you fall. | Numby Hack, cqb13 |
| [Spawner ESP](#spawner-esp) | Shows monster spawners through walls. | Numby Hack, cqb13 |
| [Sculk Range ESP](#sculk-range-esp) | Shows how far a sculk sensor hears. | Numby Hack, cqb13 |
| [Skeleton ESP](#skeleton-esp) | Draws the bones of other players. | Meteor Rejects, AntiCope |
| [New Chunks](#new-chunks) | Shows land nobody has been to. | Meteor Rejects, AntiCope |
| [Sign Historian](#sign-historian) | Remembers signs and repairs them. | Stardust, 0xTas |
| [Wax Aura](#wax-aura) | Waxes signs near you. | Stardust, 0xTas |

**HUD**

| Element | What it does | Made by |
| --- | --- | --- |
| [TargetHud](#targethud) | Shows who you are fighting: face, name, ping and health. | BlackOut, OLEPOSSU and KassuK |

## Getting started

1. Install Meteor Client and this mod, both from the same row of the table above.
2. Load a world and press **Right Shift**. The three new tabs stand next to Meteor's own.
3. Left click a module to switch it on. Right click it to see its settings and give it a key.
4. The search box finds these modules too, and so do Meteor's commands, such as `.toggle spawner-esp`.
5. For *TargetHud*, open the *HUD* tab, edit the HUD, right click an empty spot and add it.

Nothing is on when you start. Profiles, favorites and copied settings work as with Meteor's own modules.

![The three new tabs, Mace, PvP and Utility, next to Meteor's own](screenshots/menu.png)
*The three new tabs, Mace, PvP and Utility, next to Meteor's own*

## Mace

### Smasher

**Turns a normal mace hit into a smash from high up.** Hit someone while the module is on. It switches to your mace, tells the server you went up and fell on the target, and puts you back where you stood, all in one tick. The higher the fall, the more damage. *Totem Bypass* first spends the target's totem.

*From [Quzr Addon](https://github.com/OfficialSparkMC/Quzr-Addon) by Qazr1234.*

![The same single hit on a zombie with 30 health, on Mojang's server](screenshots/smasher.gif)
*The same single hit on a zombie with 30 health, on Mojang's server*

<details>
<summary>Settings (24)</summary>

| Setting | Default | What it does |
| --- | --- | --- |
| Move Step | 8 | Max distance per movement packet |
| Auto Switch | on | Auto-switch to mace |
| Rotate | on | Face target when attacking |
| Swing Hand | off | Swing hand client-side on attack |
| Return to Start | on | Return to where you were standing when you hit |
| Disable When Blocked | on | Skip the smash if the target is blocking with a recent damage source, invulnerable, or in creative mode (MaceTotemFail guard; prevents pointless death) |
| Max Damage | on | Use max safe height (300) when on, set height when off |
| Attack Height | 170 | Fall height (mace damage) used for the attack |
| Silent Swap | off | Swap to mace without sending a slot packet |
| Pierce Roofs | on | Teleport to a verified air pocket above the cave roof. The server validates the destination box, so this works on Paper/Spigot when the landing spot is clear; strict movement checks may reject it and the hit falls back to the cave headroom. |
| Totem Bypass | off | Drain totems with multi-height hits, then kill at full height |
| Detect Totem | on | Only drain if the target is actually holding a totem |
| Drain Mode | Spread | Height shape. Required damage gaps are always enforced; Spread also uses the remaining headroom, List/Incremental treat their heights as minimums |
| Drain Heights | 4, 8, 12, 16 | Heights used to drain totems before the kill |
| Base Drain Height | 4 | Minimum starting height for incremental drain attacks |
| Height Increment | 4 | Minimum added height per drain attack; raised automatically when armor needs a bigger damage jump |
| Totems To Pop | 1 | Totems to pop before the kill hit. Capped at 2: a living entity has two hands and can only use one death protector per damage hit, so a single-tick burst is at most 2 pops + 1 kill. Values above 2 are lowered on activate. |
| Height Step | 1 | Minimum separation between burst heights. The planner raises it automatically when the target's armor needs a bigger raw damage jump |
| Players | on | Smash players |
| Entities | off | Smash living entities |
| Through Walls | off | Require line of sight to smash |
| Ignore Named | off | Ignore entities with custom names |
| List Mode | Off | Whitelist or blacklist |
| Player List | empty | Comma separated |

</details>

### Macemiss

**Goes to a target near you and smashes it by itself.** It picks a target within *Range*, moves next to it in steps and does the same kind of fall. You choose the fall heights, and it can break armor first.

*From [Quzr Addon](https://github.com/OfficialSparkMC/Quzr-Addon) by Qazr1234.*

<details>
<summary>Settings (29)</summary>

| Setting | Default | What it does |
| --- | --- | --- |
| Range | 20 | Distance to detect nearby entities |
| Move Step | 20 | Max distance per move packet |
| Swing Hand | off | Swing hand client-side on attack |
| Require Full Cooldown | off | Only attack when weapon cooldown is full |
| Teleport Delay | 5 | Ticks to wait after teleport, 0 = no delay |
| Spam Rotations | off | Send 4 rotation packets before the first teleport |
| Auto Totem | off | Auto-switch back to a totem after attacking |
| Sync Client Position | off | Also update the client-side position |
| Predict Position | on | Predict target position from velocity |
| Predict Ticks | 5 | Ticks to predict ahead |
| Armor Break | off | Attack with break heights until target armor is low |
| Armor Threshold | 0 | Switch to kill heights when target armor is at or below this |
| Players | on | Target players |
| Hostile Mobs | on | Target hostile mobs |
| Animals | on | Target animals |
| Other Entities | off | Target other entities |
| Priority | Distance | Nearest / crosshair angle / lowest health |
| Armor Break Heights | 30, 60 | Heights used for armor breaking |
| Kill Heights | 10, 20, 30 | Heights used for kills |
| Totem Bypass | off | Drain totems with multi-height hits, then kill at full height |
| Detect Totem | on | Only drain if the target is actually holding a totem |
| Drain Mode | List | List: use custom height list \| Incremental: base + step per hit |
| Drain Heights | 4, 8, 12, 16 | Heights used to drain totems before the kill |
| Base Drain Height | 4 | Starting height for incremental drain attacks |
| Height Increment | 4 | Added height per drain attack |
| Totem Attacks | 4 | Number of drain attacks before the kill |
| Totems To Pop | 24 | How many totems to pop (1-198). Hits are fired across ticks so every totem pops reliably |
| Single Tick | on | Totem bypass always fires the whole hit list in one mace smash (required to beat AutoTotem) |
| Hits Per Tick | 1 | Unused - totem bypass is always a single smash |

</details>

### Mace Combo

**Keeps a mace combo going with wind charges.** Start with one mace smash of your own. The module then throws a wind charge under you, turns to the target and hits again on the way down, over and over until you miss, run out or the time is up.

*From [Nora Tweaks](https://github.com/noramibu/Nora-Tweaks) by noramibu.*

<details>
<summary>Settings (11)</summary>

| Setting | Default | What it does |
| --- | --- | --- |
| attack-range | 4.5 | Maximum range to auto-attack target. |
| target-range | 12 | Maximum range to maintain target tracking. |
| auto-rotate | on | Automatically rotate to face target. |
| chat-feedback | on | Show combo status messages. |
| max-combo-time | 30 | Maximum combo duration in seconds. |
| lock-first-mace | off | Lock to the first mace found, preventing manual switching during combo. |
| instant-wind-charge | on | Use wind charge immediately when landing without delay. |
| wind-charge-delay | 1 | Delay in ticks before jumping after wind charge (20 ticks = 1 second). |
| optimize-pitch | on | Set pitch to 85° instead of 90° for better wind charge trajectory and jump height. |
| wait-for-attack-indicator | on | Wait for attack indicator to be full before attacking, unless very close to landing. |
| close-attack-range | 2.5 | Range where attack indicator is ignored and attack happens immediately. |

</details>

### Wind Charge Jump

**Jumps for you when you throw a wind charge at your feet.** Look down and throw. The jump comes at the right moment, so you get the full height.

*From [Nora Tweaks](https://github.com/noramibu/Nora-Tweaks) by noramibu.*

<details>
<summary>Settings (5)</summary>

| Setting | Default | What it does |
| --- | --- | --- |
| pitch-threshold | 50 | Minimum downward pitch angle when throwing to trigger auto-jump (0 = horizontal, 90 = straight down). |
| require-looking-down | on | Only auto-jump when looking downward when throwing the wind charge. |
| only-on-ground | on | Only auto-jump when player is on the ground. |
| jump-delay | 1 | Delay in ticks before jumping. |
| chat-feedback | off | Send a chat message when wind charge jump is triggered. |

</details>

## PvP

### Auto Crystal+

**Places and blows up end crystals.** It works out how much each spot would hurt the enemy, you and your friends, takes the best one that is safe for you, and keeps placing and hitting.

*From [BlackOut](https://github.com/KassuK1/BlackOut) by OLEPOSSU and KassuK.*

![Slowed down here so you can see each crystal](screenshots/crystal.gif)
*Slowed down here so you can see each crystal*

<details>
<summary>Settings (64)</summary>

| Setting | Default | What it does |
| --- | --- | --- |
| instant-place | on | Ignores delay after crystal has disappeared. |
| speed-limit | 0 | Maximum amount of place packets every second. 0 = no limit. |
| place-speed | 10 | How many times should the module place per second. |
| place-delay-mode | Seconds | Should we count the delay in seconds or ticks. |
| place-delay | 0 | How many seconds after attacking a crystal should we place. |
| place-delay-ticks | 0 | How many ticks after attacking a crystal should we place. |
| slow-damage | 3 | Switches to slow speed when the target would take under this amount of damage. |
| slow-speed | 2 | How many times should the module place per second when damage is under slow damage. |
| only-own | off | Only attacks own crystals. |
| inhibit | off | Stops targeting attacked crystals. |
| existed-mode | Seconds | Should crystal existed times be counted in seconds or ticks. |
| existed | 0 | How many seconds should the crystal exist before attacking. |
| existed-ticks | 0 | How many ticks should the crystal exist before attacking. |
| sequential | Disabled | Doesn't place and attack during the same tick. |
| instant-attack | on | Delay isn't calculated for first attack. |
| explode-speed-limit | 0 | How many times to hit any crystal each second. 0 = no limit |
| explode-speed | 4 | How many times to hit crystal each second. |
| set-dead | off | Hides the crystal after hitting it. Not needed since the module already is smart enough. |
| set-dead-delay | 0.05 | How long after hitting should the crystal disappear. |
| dmg-check-mode | Normal | How safe are the placements (normal is good). |
| min-place | 4 | Minimum damage to place. |
| max-place | 8 | Max self damage for placing. |
| min-place-ratio | 1.4 | Max self damage ratio for placing (enemy / self). |
| max-friend-place | 8 | Max friend damage for placing. |
| min-friend-place-ratio | 2 | Max friend damage ratio for placing (enemy / friend). |
| explode-damage-mode | Full Check | Which things should be checked for exploding. |
| min-explode | 2.5 | Minimum enemy damage for exploding a crystal. |
| max-explode | 9 | Max self damage for exploding a crystal. |
| min-explode-ratio | 1.1 | Max self damage ratio for exploding a crystal (enemy / self). |
| max-friend-explode | 12 | Max friend damage for exploding a crystal. |
| min-friend-explode-ratio | 2 | Min friend damage ratio for exploding a crystal (enemy / friend). |
| force-pop | 1 | Ignores damage checks if any enemy will be popped in x hits. |
| anti-friend-pop | 1 | Cancels any action if any friend will be popped in x hits. |
| anti-self-pop | 1 | Cancels any action if you will be popped in x hits. |
| render | on | Renders box on placement. |
| render-mode | Black Out | What should the render look like. |
| render-time | 0.3 | How long the box should remain in full alpha value. |
| fade-mode | Normal | How the box should appear and go. |
| earth-fade-mode | Normal | How the box should go. |
| fade-time | 1 | How long the fading should take. |
| animation-move-speed | 1 | How fast should blackout mode box move. |
| animation-move-exponent | 2 | Moves faster when longer away from the target. |
| animation-exponent | 3 | How fast should blackout mode box grow. |
| auto-mine-damage | 1.1 | Prioritizes placing on automine target block. |
| auto-mine-place | on | Ignores automine block before if actually breaks. |
| auto-mine-progress | 0.95 | Ignores the block after it has reached this progress. |
| auto-mine-spam | off | Spams crystals before the block breaks. |
| auto-mine-broken | Near | Doesn't place on automine block. |
| piston-crystal-attack | on | Doesn't attack the crystal placed by piston crystal. |
| piston-crystal-placing | on | Doesn't place crystals when piston crystal is enabled. |
| place | on | Places crystals. |
| explode | on | Explodes crystals. |
| pause-eat | off | Pauses while eating. |
| performance-mode | off | Doesn't calculate placements as often. |
| smart-rotations | on | Looks at the top of placement block to make the ca faster. |
| ignore-terrain | on | Spams trough terrain to kill your enemy. |
| switch-mode | Disabled | Mode for switching to crystal in main hand. |
| id-predict | off | Hits the crystal before it spawns. |
| id-start-offset | 1 | How many id's ahead should we attack. |
| id-packet-offset | 1 | How many id's ahead should we attack between id packets. |
| id-packets | 1 | How many packets to send. |
| extrapolation-smoothening | 2 | How many earlier ticks should be used in average calculation for extrapolation motion. |
| render-extrapolation | off | Renders boxes at players' predicted positions. |
| render-self-extrapolation | off | Renders box at your predicted position. |

</details>

### Piston Crystal

**Pushes a crystal into an enemy in a hole.** It places a piston, a crystal and redstone next to the hole. The piston pushes the crystal over the enemy's head, and it blows up there.

*From [BlackOut](https://github.com/KassuK1/BlackOut) by OLEPOSSU and KassuK.*

![The boxes show where the piston, the redstone torch and the crystal go](screenshots/piston.gif)
*The boxes show where the piston, the redstone torch and the crystal go*

<details>
<summary>Settings (11)</summary>

| Setting | Default | What it does |
| --- | --- | --- |
| fire | off | Uses fire to blow up the crystal. |
| redstone | Torch | What kind of redstone to use. |
| always-attack | off | Attacks all crystals blocking crystal placing. |
| attack-speed | 4 | How many times to attack the crystal every second. |
| piston-crystal | 0 | How many seconds to wait between placing piston and crystal. |
| crystal-fire | 0.2 | How many seconds to wait between placing crystal and fire. |
| crystal-redstone | 0.2 | How many seconds to wait between placing crystal and redstone. |
| redstone-mine | 0.2 | How many seconds to wait between placing redstone and starting to mine it. |
| mine-piston | 0.2 | How many seconds to wait after mining the redstone before starting a new cycle. |
| toggle-move | off | Toggles when you move. |
| toggle-enemy-move | off | Toggles when your target moves. |

</details>

### Anchor Aura+

**Fights with respawn anchors.** It places an anchor near the enemy, fills it with glowstone and sets it off. Anchors only explode outside the Nether.

*From [BlackOut](https://github.com/KassuK1/BlackOut) by OLEPOSSU and KassuK.*

![It places a respawn anchor, charges it and blows it up](screenshots/anchor.gif)
*It places a respawn anchor, charges it and blows it up*

<details>
<summary>Settings (7)</summary>

| Setting | Default | What it does |
| --- | --- | --- |
| pause-eat | on | Pauses when you are eating. |
| switch-mode | Silent | Switching method. Silent is the most reliable but doesn't work everywhere. |
| logic-mode | Break Place | Whether the speed limits placing or blowing up. |
| speed | 2 | How many anchors should be blown every second. |
| min-damage | 8 | Minimum damage required to place. |
| max-damage | 6 | Maximum damage to self. |
| min-damage-ratio | 2 | Damage ratio between enemy damage and self damage (enemy / self). |

</details>

### Surround+

**Walls in your legs with obsidian.** It fills every open spot around your feet, and fills it again when someone breaks it. Crystals then do far less to you.

*From [BlackOut](https://github.com/KassuK1/BlackOut) by OLEPOSSU and KassuK.*

![Obsidian goes up around you, and a broken block is replaced](screenshots/surround.gif)
*Obsidian goes up around you, and a broken block is replaced*

<details>
<summary>Settings (13)</summary>

| Setting | Default | What it does |
| --- | --- | --- |
| center | off | Moves to block center before surrounding. |
| smart-center | on | Only moves until whole hitbox is inside target block. |
| phase-friendly | on | Doesn't center if clipped inside a block. |
| packet | off | Doesn't show the blocks before the server does. |
| extend | on | Also surrounds players that stand in the way. |
| toggle-move | off | Toggles when you move to another block. |
| toggle-vertical | Up | Toggles when you move up or down. |
| multi-cooldown | 0.3 | Waits x seconds before trying to place at the same position if there is more than 1 missing block. |
| single-cooldown | 0.02 | Waits x seconds before trying to place at the same position if there is only 1 missing block. |
| attack | off | Attacks crystals blocking surround. |
| attack-speed | 4 | How many times to attack every second. |
| always-attack | off | Attacks crystals even when surround block isn't broken. |
| anti-cev | off | Attacks crystals placed on surround blocks. |

</details>

### Hole Fill Rewrite

**Fills the holes an enemy could hide in.** It watches where enemies stand, walk and look, and closes safe holes near them, but not the one you are going to.

*From [BlackOut](https://github.com/KassuK1/BlackOut) by OLEPOSSU and KassuK.*

![Holes near the enemy are filled before they can hide in one](screenshots/holes.gif)
*Holes near the enemy are filled before they can hide in one*

<details>
<summary>Settings (14)</summary>

| Setting | Default | What it does |
| --- | --- | --- |
| efficient | on | Only places if the hole is closer to target. |
| near | on | Fills holes an enemy is near to. |
| above | on | Only places if target is above the hole. |
| ignore-hole | on | Doesn't place if enemy is in a hole. |
| walking | on | Fills holes an enemy walks to. |
| looking | on | Fills holes an enemy looks at. |
| ignore-self-hole | on | Doesn't check 'efficient' if you are in a hole. |
| self-above | on | Only checks 'efficient' if you are above the hole. |
| self-distance | 0 | Doesn't place if the block is this close to you. |
| self-walking | on | Doesn't fill holes you are walking to. |
| delay | 0.3 | Waits x seconds before trying to place at the same position again. |
| single | on | Fills 1x1 holes |
| double | on | Fills 2x1 block holes |
| quad | on | Fills 2x2 block holes |

</details>

### Hole Snap

**Pulls you into the nearest safe hole.** Switch it on near a hole and it moves you to the middle of it.

*From [BlackOut](https://github.com/KassuK1/BlackOut) by OLEPOSSU and KassuK.*

<details>
<summary>Settings (16)</summary>

| Setting | Default | What it does |
| --- | --- | --- |
| jump | off | Jumps to the hole (very useful). |
| jump-cooldown | 5 | Ticks between jumps. |
| range | 3 | Horizontal range for finding holes. |
| down-range | 3 | Vertical range for finding holes. |
| collisions-to-disable | 15 | 0 = doesn't disable. |
| rubberbands-to-disable | 1 | 0 = doesn't disable. |
| speed | 0.2873 | Movement Speed. |
| speed-boost | off | Moves at another speed for the first ticks. |
| boosted-speed | 0.5 | Movement Speed. |
| boost-ticks | 3 | How many boosted speed packets should be sent before returning to normal speed. |
| timer | 10 | Sends packets faster. |
| single-target | on | Only chooses target hole once. |
| hole-depth | 3 | How deep a hole has to be. |
| single-holes | on | Targets single block holes. |
| double-holes | on | Targets double holes. |
| quad-holes | on | Targets quad holes. |

</details>

### Auto Mine

**Breaks the blocks that protect an enemy.** It picks the block worth breaking around an enemy, or takes the one you click, and draws the progress as a box.

*From [BlackOut](https://github.com/KassuK1/BlackOut) by OLEPOSSU and KassuK.*

<details>
<summary>Settings (20)</summary>

| Setting | Default | What it does |
| --- | --- | --- |
| pause-sword | off | Doesn't mine while holding sword. |
| mine-start-swing | on | Renders swing animation when starting mining. |
| mine-end-swing | on | Renders swing animation when ending mining. |
| auto-mine | on | Chooses blocks to mine by itself. |
| manual-mine | on | Sets target block to the block you clicked. |
| manual-instant | off | Uses civ mine when mining manually. |
| manual-remine | off | Mines the manually mined block again. |
| fast-remine | off | Calculates mining progress from last block broken. |
| manual-range-reset | on | Resets manual mining if out of range. |
| reset-on-switch | off | Resets mining when switched held item. |
| speed | 1 | Vanilla speed multiplier. |
| instant-delay | 0.5 | Delay between civ mines. |
| on-ground-check | on | Mines 5x slower when not on ground. |
| effect-check | on | Modifies mining speed depending on haste and mining fatigue. |
| water-check | on | Mines 5x slower while submerged in water. |
| explode-speed | 2 | How many times to attack a crystal every second. |
| explode-time | 2 | Tries to attack a crystal for this many seconds. |
| explode-crystal | off | Attacks the crystal we placed. |
| animation-exponent | 3 | 3 - 4 look cool. |
| shape-mode | Both | Which parts of render should be rendered. |

</details>

### Auto Pearl

**Puts you inside a wall with an ender pearl.** It turns you to the block at your feet and throws the pearl at the right angle.

*From [BlackOut](https://github.com/KassuK1/BlackOut) by OLEPOSSU and KassuK.*

<details>
<summary>Settings (5)</summary>

| Setting | Default | What it does |
| --- | --- | --- |
| cc-bypass | off | Does funny stuff to bypass cc's anti delay. |
| cc-switch-mode | Silent | Which method of switching should be used for cc items. |
| switch-mode | Silent | Which method of switching should be used. |
| pitch | 85 | How deep down to look. |
| instant-rotation | off | Instantly rotates. |

</details>

### Aim Assist

**Turns your view to a target.** It follows the closest or weakest target in range at the speed you set.

*From [Meteor Rejects](https://github.com/AntiCope/meteor-rejects) by AntiCope.*

<details>
<summary>Settings (7)</summary>

| Setting | Default | What it does |
| --- | --- | --- |
| instant-look | off | Instantly looks at the entity. |
| range | 5 | The range at which an entity can be targeted. |
| fov | 360 | Will only aim entities in the fov. |
| ignore-walls | off | Whether or not to ignore aiming through walls. |
| priority | Lowest Health | How to filter targets within range. |
| aim-target | Body | Which part of the entities body to aim at. |
| speed | 5 | How fast to aim at the entity. |

</details>

### Anti Bot

**Ignores fake players.** Some servers put invisible fake players next to you to catch auras. This removes them on your side.

*From [Meteor Rejects](https://github.com/AntiCope/meteor-rejects) by AntiCope.*

<details>
<summary>Settings (6)</summary>

| Setting | Default | What it does |
| --- | --- | --- |
| remove-invisible | on | Removes bot only if they are invisible. |
| null-gamemode | on | Removes players without a gamemode |
| null-entry | on | Removes players without a player entry |
| null-profile | on | Removes players without a game profile |
| ping-check | off | Removes players using ping check |
| null-exception | off | Removes players if a NullPointerException occurred |

</details>

### Auto Pot

**Drinks or throws healing potions when you are low.** When your health falls under *health*, it takes a healing potion from your hotbar, uses it and goes back to your item.

*From [Meteor Rejects](https://github.com/AntiCope/meteor-rejects) by AntiCope.*

<details>
<summary>Settings (5)</summary>

| Setting | Default | What it does |
| --- | --- | --- |
| splash-potions | on | Allow the use of splash potions |
| health | 15 | If health goes below this point, Healing potions will trigger. |
| pause-auras | on | Pauses all auras when eating. |
| pause-baritone | on | Pause baritone when eating. |
| rotate | on | Forces you to rotate downwards when throwing splash potions. |

</details>

### Shield Bypass

**Hits around a raised shield.** When you hit someone who is blocking, it tells the server you stand behind them for that one hit.

*From [Meteor Rejects](https://github.com/AntiCope/meteor-rejects) by AntiCope.*

<details>
<summary>Settings (1)</summary>

| Setting | Default | What it does |
| --- | --- | --- |
| ignore-axe | on | Ignore if you are holding an axe. |

</details>

### Shared BlackOut settings

*Facing, Range, Raytrace, Rotate, Server, Swing*. The settings all BlackOut modules share. These six are not switched on. Open them to set how far, how fast and from which side the BlackOut modules above work.

<details>
<summary>Facing (4)</summary>

| Setting | Default | What it does |
| --- | --- | --- |
| strict-direction | off | Doesn't place on faces which aren't in your direction. |
| unblocked | off | Doesn't place on faces that have block on them. |
| air-place | off | Allows placing blocks in air. |
| max-height | New | Doesn't place on top sides of blocks at max height. Old: 1.12, New: 1.17+ |

</details>

<details>
<summary>Range (18)</summary>

| Setting | Default | What it does |
| --- | --- | --- |
| place-range | 5.2 | Range for placing. |
| place-range-walls | 5.2 | Range for placing behind blocks. |
| place-range-from | Eyes | Where to calculate place ranges from. |
| place-range-mode | Ncp | Where to calculate place ranges from. |
| place-height | 0.5 | The height to calculate ranges from. |
| attack-range | 4.8 | Range for attacking entities. |
| attack-range-walls | 4.8 | Range for attacking entities behind blocks. |
| reduce | off | Reduces range on every hit by reduce step until it reaches (range - reduce amount). |
| reduce-amount | 0.8 | Check description from 'Reduce' setting. |
| reduce-step | 0.14 | Check description from 'Reduce' setting. |
| attack-range-from | Eyes | Where to calculate ranges from. |
| attack-range-mode | Ncp | Where to calculate ranges from. |
| attack-height | 1 | The height above feet to calculate ranges from. |
| mining-range | 4.8 | Range for mining blocks. |
| mining-range-walls | 4.8 | Range for mining blocks behind other blocks. |
| mining-range-from | Eyes | Where to calculate mining ranges from. |
| mining-range-mode | Ncp | Where to calculate mining ranges from. |
| mining-height | 0.5 | The height above block bottom to calculate ranges from. |

</details>

<details>
<summary>Raytrace (6)</summary>

| Setting | Default | What it does |
| --- | --- | --- |
| place-traces | off | Raytraces when placing. |
| place-mode | Single Point | Place trace mode. |
| place-exposure | 50 | How many % of the block should be seen. |
| attack-traces | off | Raytraces when attacking. |
| attack-mode | Single Point | Attack trace mode. |
| attack-exposure | 50 | How many % of the entity should be seen. |

</details>

<details>
<summary>Rotate (6)</summary>

| Setting | Default | What it does |
| --- | --- | --- |
| vanilla-rotation | off | Turns your head. |
| yaw-step | 90 | How many yaw degrees should be rotated each packet. |
| pitch-step | 45 | How many pitch degrees should be rotated each packet. |
| yaw-randomization |  | Changes the yaw step by up to this much each time. |
| pitch-randomization |  | Changes the pitch step by up to this much each time. |
| mining-rotate-timing | End | When to rotate to the mined block. |

</details>

<details>
<summary>Server (2)</summary>

| Setting | Default | What it does |
| --- | --- | --- |
| cc-hitboxes | off | Newly placed crystals require 1 block tall space without entity hitboxes. |
| 1.12.2-crystals | off | Requires 2 block tall space to place crystals. |

</details>

<details>
<summary>Swing (3)</summary>

| Setting | Default | What it does |
| --- | --- | --- |
| mining-swing | Double | Swings your hand when you mine a block. |
| attack-swing | on | Swings your hand when you attack any entity. |
| attack-state | Post | Should we swing our hand before or after the action. |

</details>

## Utility

### Auto Farm

**Runs a crop field for you.** It tills wet dirt, plants, uses bone meal, harvests what is ripe and plants it again, for the crops you choose.

*From [Meteor Rejects](https://github.com/AntiCope/meteor-rejects) by AntiCope.*

![Ripe wheat is harvested and planted again](screenshots/farm.gif)
*Ripe wheat is harvested and planted again*

<details>
<summary>Settings (9)</summary>

| Setting | Default | What it does |
| --- | --- | --- |
| only-replant | on | Only replant planted crops. |
| range | 4 | Auto farm range. |
| blocks-per-tick | 1 | Amount of operations that can be applied in one tick. |
| rotate | on | Whether or not to rotate towards block. |
| till | on | Turn nearby dirt into farmland. |
| moist | on | Only till moist blocks. |
| harvest | on | Harvest crops. |
| plant | on | Plant crops. |
| bonemeal | on | Bonemeal crops. |

</details>

### Villager Roller

**Rerolls a librarian until the book you want comes up.** Click a villager with a lectern. It breaks and places the lectern again and again, reads the offer, and stops with a sound at an enchantment from your list that is cheap enough.

*From [Meteor Villager Roller](https://github.com/maxsupermanhd/meteor-villager-roller) by maxsuperman.*

<details>
<summary>Settings (15)</summary>

| Setting | Default | What it does |
| --- | --- | --- |
| disable-when-found | on | Disable enchantment from list if found |
| disconnect-when-found | off | Disconnect from server when enchantment from list if found |
| save-list-to-config | on | Toggles saving and loading of rolling list to config and copypaste buffer |
| enable-sound | on | Plays sound when it finds desired trade |
| sound-pitch | 1 | Playing sound pitch |
| sound-volume | 1 | Playing sound volume |
| pause-on-screens | on | Pauses rolling if any screen is open |
| rotate-place | on | Look to the block while placing it? |
| place-fail-delay | 1500 | Delay after failed block place (milliseconds) |
| place-fail-disable | off | Disables roller if block placement fails |
| max-profession-wait-time | 0 | Time to wait if villager does not take profession (milliseconds). Zero = unlimited. |
| only-tradeable | off | Hide enchantments that are not marked as tradeable |
| sort-enchantments | on | Show enchantments sorted by their name |
| CivBreak | off | Uses CivBreak to mine the lectern instantly. Best to just stay over the lectern slot. |
| interact-retry | 0 | If server did not acknowledge villager interact packet, send another one after this many ticks. Zero = no retries. |

</details>

### Auto Trade

**Buys chosen offers from villagers.** Make a list of offers with their items and highest prices. When you open a villager's trades, it buys the ones that match.

*From [Meteorist](https://github.com/Zgoly/Meteorist) by zgoly.*

<details>
<summary>Settings (5)</summary>

| Setting | Default | What it does |
| --- | --- | --- |
| use-final-count | on | Use final count after discounts, or base count. |
| enabled | on | Enables this offer. |
| offer-id | 0 | ID of offer to select. |
| one-offer-per-tick | on | One offer per tick. |
| close-when-done | off | Closes the trade screen when done. |

</details>

### Inventory Organizer

**Keeps your items in fixed slots.** Write rules such as *sword in slot 0, food in slot 8*. It moves things to their slot all the time, or when you pick something up or close a chest.

*From [Meteorist](https://github.com/Zgoly/Meteorist) by zgoly.*

![One run with six rules: sword, pickaxe, axe, food, torches and totem](screenshots/inventory-organizer.png)
*One run with six rules: sword, pickaxe, axe, food, torches and totem*

<details>
<summary>Settings (14)</summary>

| Setting | Default | What it does |
| --- | --- | --- |
| name | empty | The name of the rule. |
| target-slot | 0 | Inventory slot index to place items into (0-8: Hotbar, 9-35: Main Inventory, 36-39: Armor, 40: Offhand). |
| mode | Simple | Simple: list of items. Advanced: Starscript expression. |
| expression | empty | Starscript expression per item; wrap it in {braces} and make it produce true/false. |
| execution-mode | Continuous | Continuous: organize every tick. OnEvent: on container close or item pickup. Once: run once and disable. |
| trigger-on-container-close | on | Automatically organize inventory when closing containers. |
| trigger-on-pickup | on | Automatically organize inventory when items are picked up. |
| delay | 1 | Delay in ticks between sorts (1 = every tick). |
| max-sorts-per-tick | 1 | Maximum number of swaps to perform per tick. |
| prevent-drop-selected | on | Prevents dropping selected items (e.g., via Q key) that match active slot rules. |
| hotbar | on | Search for items to sort in the hotbar (slots 0-8). |
| main-inventory | on | Search for items to sort in the main inventory (slots 9-35). |
| armor | on | Search for items to sort in the armor slots (36-39). |
| offhand | on | Search for items to sort in the offhand slot (40). |

</details>

### Auto Repair

**Sends `/repair` when your gear is worn.** It checks what you wear and hold, and sends the command at the durability you set. The server needs that command.

*From [Meteorist](https://github.com/Zgoly/Meteorist) by zgoly.*

<details>
<summary>Settings (2)</summary>

| Setting | Default | What it does |
| --- | --- | --- |
| mode | Percentage | Total - calculate item durability in numbers; Percentage - calculate item durability in percentage. |
| delay | 20 | Delay after sending a command in ticks (20 ticks = 1 sec). |

</details>

### Auto Log+

**Leaves the server when something you chose happens.** It can watch the clock, your coordinates, height, hunger, ping, and other players coming into view.

*From [Numby Hack](https://github.com/cqb13/Numby-hack) by cqb13.*

<details>
<summary>Settings (19)</summary>

| Setting | Default | What it does |
| --- | --- | --- |
| time-log | off | Logs you out after at a set time. |
| time | 12:00 | The time to log you out (uses 24 hour time). |
| location-log | off | Disconnects when you reach set coordinates. |
| one-axis-log | off | Disconnects when you reach set coordinates on a specific axis. |
| select-axis | X | The axis with the exact log coords. |
| dimension | Nether | Dimension for the coords. |
| x-coords | 0 | The X coords it should log you out. |
| z-coords | -1000 | The Z coords it should log you out. |
| radius | 64 | The distance around the destination to log out at. |
| y-log | off | Disconnects if you go above or bellow a set Y level |
| y-log-mode | Bellow | Log out if you are above or bellow the set level |
| y-log-limit | 81 | The y level at which the log out will trigger |
| ping-log | off | Disconnects when your ping is above a certain value. |
| ping-value | 1000 |  |
| hunger-log | off | Disconnects when your hunger falls bellow a certain value. |
| hunger-threshold | 6 |  |
| enemy | off | Disconnects when a player not on your friends list appears in render distance. |
| toggle-auto-reconnect | on | Turns off auto reconnect when disconnecting. |
| toggle-off | on | Disables Time Log after usage. |

</details>

### Safety Net

**Catches you when you fall.** It places a block under you at the height you set, for work over the void or a long drop.

*From [Numby Hack](https://github.com/cqb13/Numby-hack) by cqb13.*

<details>
<summary>Settings (11)</summary>

| Setting | Default | What it does |
| --- | --- | --- |
| safetynet | Safety Net | Which safety mode to use. |
| safetynet level | 1 | The Y level of the safety net. |
| safetynet-window | 10 | The activation window +Y from Y level lock. |
| y-slowdown-multiplier | 0.7 | Y velocity slowdown multiplier. |
| auto-switch | on | Automatically swaps to a block before placing. |
| swing | off | Renders your client-side swing. |
| rotate | on | Rotates towards the blocks being placed. |
| blocks-filter | Blacklist | How to use the block list setting |
| shape-mode | Both | How the shapes are rendered. |
| side-color | a color | The side color of the target block rendering. |
| line-color | a color | The line color of the target block rendering. |

</details>

### Spawner ESP

**Shows monster spawners through walls.** Each mob gets its own color, and the coordinates are written in chat.

*From [Numby Hack](https://github.com/cqb13/Numby-hack) by cqb13.*

![Five spawners behind a wall, each in the color of its mob](screenshots/spawner-esp.png)
*Five spawners behind a wall, each in the color of its mob*

<details>
<summary>Settings (3)</summary>

| Setting | Default | What it does |
| --- | --- | --- |
| DisplayCoords | on | Displays coords of found spawners in chat |
| shape-mode | Both | How the shapes are rendered. |
| render-distance | 32 | How many chunks around the player to show detected spawners. |

</details>

### Sculk Range ESP

**Shows how far a sculk sensor hears.** A ring on the ground marks the edge. Close to the sensor it becomes a ball.

*From [Numby Hack](https://github.com/cqb13/Numby-hack) by cqb13.*

![How far a sculk sensor hears](screenshots/sculk-range-esp.png)
*How far a sculk sensor hears*

<details>
<summary>Settings (13)</summary>

| Setting | Default | What it does |
| --- | --- | --- |
| hide-when-sneaking | off | Hides range indicator when the player is sneaking. |
| only-render-impactful | off | Only shows the ranges of sculk sensors that can trigger redstone or shriekers. |
| render-distance | 32 | How many chunks around the player to show detected sculk sensors. |
| smart-rendering | on | Renders ranges as circles, switches to spheres when the player get with a certain range. |
| smart-render-distance | 10 | How many blocks away from the sensor to switch to sphere rendering. |
| shape | Circle | The shape type to use. |
| shape-color | a color | Color of the range indicator. |
| advanced-view | off | Detects and indicats sculk sensors that give redstone output or have shriekers in range. |
| redstone-shape-color | a color | Color of the range indicator with redstone output. |
| shrieker-shape-color | a color | Color of the range indicator with a shrieker in range. |
| render-circle-at-player-height | off | Render the circular range indicator at player height. |
| circle-thickness | 0.08 | The thickness of the circle. |
| gradation | 30 | Determines the smoothness of the sphere shape. Higher values produce a smoother sphere, lower values make it more blocky. |

</details>

### Skeleton ESP

**Draws the bones of other players.** A line for each arm, leg, back and head shows how a player stands, also through walls.

*From [Meteor Rejects](https://github.com/AntiCope/meteor-rejects) by AntiCope.*

![The bones of a player behind tinted glass](screenshots/skeleton-esp.png)
*The bones of a player behind tinted glass*

<details>
<summary>Settings (2)</summary>

| Setting | Default | What it does |
| --- | --- | --- |
| players-color | a color | The other player's color. |
| distance-colors | off | Changes the color of skeletons depending on distance. |

</details>

### New Chunks

**Shows land nobody has been to.** Water and lava only start to flow when a chunk is made. From that it marks new chunks and old ones in two colors.

*From [Meteor Rejects](https://github.com/AntiCope/meteor-rejects) by AntiCope.*

<details>
<summary>Settings (3)</summary>

| Setting | Default | What it does |
| --- | --- | --- |
| remove | on | Removes the cached chunks when disabling the module. |
| render-height | 0 | The height at which new chunks will be rendered |
| shape-mode | Both | How the shapes are rendered. |

</details>

### Sign Historian

**Remembers signs and repairs them.** It keeps the text of signs you have seen. If one is broken or changed, it shows where, and writes the old text again when you put a sign there.

*From [Stardust](https://github.com/0xTas/stardust) by 0xTas.*

<details>
<summary>Settings (15)</summary>

| Setting | Default | What it does |
| --- | --- | --- |
| ESP-signs | on | Quick toggle for broken/modified ESP. |
| ESP-range | 128 | Range in blocks to render broken or modified signs. |
| dynamic-color | on | Derive ESP side color from the sign's wood type. |
| destroyed/Missing-signs-ESP | a look | Tip: left-click on the block a ghost sign is rendered on to view its original text content in your chat. |
| modified-signs-ESP | a look | Tip: right-click on a modified sign to view its original text content in your chat. |
| strict-mode | off | Only consider signs to be restored if they have the same dye color and glow ink values as the original. |
| persistence | off | Save sign data to a file in order to persist SignHistorian's powers across play-sessions. |
| ignore-purposefully-broken | off | Ignores signs you break on purpose (but still tracks them in case you change your mind later.) |
| wax-restored-signs | on | Automatically waxes signs that SignHistorian has restored. |
| packet-delay | 20 | How many ticks to delay before sending the UpdateSign packet. Lower values have a higher chance of being rejected by the AC. |
| content-blacklist | off | Ignore signs that contain specific words or phrases (line-separated list in sign-historian/content-blacklist.txt) |
| mob-grief-alarm | on | Warns you when nearby signs are in danger of an approaching creeper or wither. |
| chat-notification | on | Warns you in chat when nearby signs are in danger of an approaching creeper. |
| volume | 0 |  |
| grief-prevention-ESP | a look |  |

</details>

### Wax Aura

**Waxes signs near you.** It uses honeycombs on signs in reach, so nobody can change the text.

*From [Stardust](https://github.com/0xTas/stardust) by 0xTas.*

<details>
<summary>Settings (9)</summary>

| Setting | Default | What it does |
| --- | --- | --- |
| hotbar-only | off | Only use honeycombs if they're already in your hotbar. |
| swap-back | on | Swap honeycombs back to where they came from in your inventory after using. |
| standing-still | off | Wait until you are standing still to wax signs. Prevents rubberbanding with a low tick-rate value. |
| hanging-signs | on | Wax hanging signs in addition to other types of signs. |
| content-blacklist | off | Ignore waxing signs that contain specific words or phrases (line-separated list in waxaura-blacklist.txt) |
| ESP-unwaxed-signs | off | Render signs which aren't yet waxed through walls. |
| ESP-range | 128 | Range in blocks to render unwaxed signs. |
| ESP-settings | a look |  |
| tick-rate | 2 |  |

</details>

### TargetHud

**Shows who you are fighting.** An element for Meteor's HUD editor: the player your PvP modules are fighting, with face, name, ping and health. The *Mode* setting has two more looks, which show the distance too.

*From [BlackOut](https://github.com/KassuK1/BlackOut) by OLEPOSSU and KassuK.*

![TargetHud shows the player you are fighting](screenshots/targethud.png)
*TargetHud shows the player you are fighting*

## Good to know

- **Crystals on Horizon servers:** a server hosted with Horizon itself ignores hits on end crystals more than 3 blocks from your eyes to the edge of the crystal. If a crystal stays standing, set *Attack Range* and *Attack Range Walls* in the *Range* module to 3.9.
- **Auto Crystal+** never hits with silent switching and the default `switch-penalty`. Hold the crystals, or set `switch-penalty` to 0. The original does the same.
- **Auto Mine** with silent switching doesn't break blocks with an Efficiency pickaxe. Hold the pickaxe instead.
- **Auto Farm** does nothing until you choose crops. Its lists start empty, as in the original.
- **Safety Net** turns itself off when you stand on a block. Switch it on while you fall or fly.
- **Sign Historian** only draws while another player is in the player list. Its alarm is silent until you raise `volume`.
- **Smasher** is made for Paper servers. Mojang's own server allows at most 17 blocks of fall in one hit. There, turn *Max Damage* off and set *Attack Height* to 17 or less. Higher jumps are refused, and only your normal hit counts.
- **Smasher on Horizon servers:** a server hosted with Horizon itself counts only your normal hit, so Smasher adds no damage there. *Macemiss* does work on them.
- **Macemiss** moves in steps of 20 blocks by default, as in the original. Mojang's own server refuses some of them. Set *Move Step* to 8 there.
- **Piston Crystal** throws you back like any crystal. If that puts you out of reach, it waits until you are near again.
- The settings that swing your hand when placing or using do nothing on these Minecraft versions.

## Differences from the originals

Mistakes of the originals that are repaired here:

- Piston Crystal turned to the wrong side for some directions, and placed the piston before the server had turned you. It now turns two ticks earlier.
- The PvP modules did not notice when the server turned you, for example with a teleport.
- Sign Historian waxed a restored sign before its text was sent, so it stayed blank. It also counted signs in unloaded chunks as destroyed.
- Villager Roller opened the trades with the click that chose the villager, and paused at once.
- Auto Trade with `one-offer-per-tick` off bought every trade after the first match.
- Safety Net sent a placing packet every tick while far above its level.
- Sculk Range ESP recognises comparators.
- A rule with a mistake in it reports that once, not every tick.

Left out:

- BlackOut's setting `1.12.2 Damage`, which did nothing in the original, and its Swing Modifier.
- What BlackOut's modules do differently while its own Suicide module is on. That module is not in the pack.
- LegitMaceKill (Nora Tweaks), SpearKill and MaceBreakerPro (Quzr Addon), Auto Craft and Ore Sim (Meteor Rejects). Their code comes from projects without a licence, or could not be traced.

## Multiplayer

This is an addon for a utility client. Most servers forbid it and can ban you for it. Use it in singleplayer, on your own server, or where the server allows it. An anticheat may flag it. Check the server's rules first.

## Questions

**What has been tried in game?**  
Every module was switched on and off in a test game. These were also watched doing their work on a local server with a second player: *Surround+*, *Hole Fill*, *Auto Crystal+*, *Piston Crystal*, *Anchor Aura+*, *Macemiss*, *Smasher*, *Auto Farm*, *Inventory Organizer*, *Spawner ESP*, *Sculk Range ESP*, *Skeleton ESP* and *TargetHud*. The pictures on this page are from those tests.

These five were also measured against Mojang's own Minecraft 26.3 server:

- **Auto Crystal+**: hits crystals at every distance up to its default range of 4.8 blocks, and none beyond it.
- **Smasher**: 32 damage where the same hit does 6 without it, from 17 blocks up.
- **Macemiss**: 42 damage with a *Kill Height* of 8 blocks and 55 with 17, on a target without armor.
- **Piston Crystal**: on every side of the enemy, and again after each blast as long as you stay in reach.
- **Shield Bypass**: 8 damage through a raised shield, 0 without it.

**What has not been tried yet?**  
Public servers, Paper servers and real fights. *Smasher* above 17 blocks and its totem bypass need a Paper server. On Windows the code was only checked to compile. Please open an issue if something does not work.

**Do Fabric addons work with this?**  
No. A Meteor addon for Fabric is Java. It has to be rewritten for Horizon, as the ones here were.

**Can I get banned for using this?**  
Yes. Use it in your own worlds and on servers that allow it.

## Install

1. Download the two files for your Horizon build from the table at the top.
2. Put both in the `horizon-native-mods` folder of your instance and turn them on in the Horizon launcher.
3. Start the game. The launcher builds the mods and asks you to allow native code. Native mods run with your user rights, so only allow ones you trust. All the source is here to read.

**Build it yourself:** put this repository and [horizon-meteor-client](https://github.com/ItsTheLemon/horizon-meteor-client) next to each other in one folder and run `horizon-launcher native-build path/to/that/folder`. The `main` branch is for Minecraft 26.4.1, and the [`mc-26.3`](https://github.com/ItsTheLemon/horizon-meteor-addons/tree/mc-26.3) branch is for 26.3.

## Credits

The ideas, the designs and the original code belong to the people below. They don't make, endorse or support this port, so please report its problems [here](https://github.com/ItsTheLemon/horizon-meteor-addons/issues) and not to them.

| Original addon | By | Licence | Modules here |
| --- | --- | --- | --- |
| [Quzr Addon](https://github.com/OfficialSparkMC/Quzr-Addon) | Qazr1234 | GPL-3.0 | Smasher, Macemiss |
| [Nora Tweaks](https://github.com/noramibu/Nora-Tweaks) | noramibu | CC0 | Mace Combo, Wind Charge Jump |
| [BlackOut](https://github.com/KassuK1/BlackOut) | OLEPOSSU and KassuK | GPL-3.0 | Auto Crystal+, Piston Crystal, Anchor Aura+, Surround+, Hole Fill Rewrite, Hole Snap, Auto Mine, Auto Pearl, Facing, Range, Raytrace, Rotate, Server, Swing, TargetHud |
| [Meteor Rejects](https://github.com/AntiCope/meteor-rejects) | AntiCope | GPL-3.0 | Aim Assist, Anti Bot, Auto Pot, Shield Bypass, Auto Farm, Skeleton ESP, New Chunks |
| [Meteorist](https://github.com/Zgoly/Meteorist) | zgoly | GPL-3.0 | Auto Trade, Inventory Organizer, Auto Repair |
| [Numby Hack](https://github.com/cqb13/Numby-hack) | cqb13 | GPL-3.0 | Auto Log+, Safety Net, Spawner ESP, Sculk Range ESP |
| [Stardust](https://github.com/0xTas/stardust) | 0xTas | GPL-3.0 | Sign Historian, Wax Aura |
| [Meteor Villager Roller](https://github.com/maxsupermanhd/meteor-villager-roller) | maxsuperman | GPL-3.0 | Villager Roller |

- BlackOut was written for Minecraft 1.21. [MCDxAI's update of it](https://github.com/MCDxAI/blackout-addon-updated) (GPL-3.0) was read for how newer versions work.
- New Chunks goes back to BleachHack, and Safety Net to Tanuki, both GPL-3.0.
- Meteor Client itself: [MeteorDevelopment](https://github.com/MeteorDevelopment/meteor-client), GPL-3.0.
- Horizon port: [ItsTheLemon](https://github.com/ItsTheLemon), written with the help of AI (Claude).

## Licence

GPL-3.0: [LICENSE](LICENSE). The icon is made for this port and isn't a logo of any of the originals.

Not an official Minecraft product. Not approved by or associated with Mojang or Microsoft.
