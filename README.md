# Sneak Miner

A Pojarush / Horizon server mod. Hold sneak and break a block: up to 63 more blocks of the same kind next to it
(within 8 blocks, diagonals count) break with it, 64 in all.

- Works for stone-like blocks, dirt-like blocks, logs, planks and ores, and only with the right tool in hand
  (pickaxe, shovel or axe) renamed `EXCAVATOR` at an anvil (capitals as written).
- `/sneakminer` turns it off or on for you.
- Not active in creative or spectator mode.
- The extra blocks do not wear the tool down.

How it knows you sneak: the server mod makes three scoreboard objectives (`pr_sn`, `pr_sp`, `pr_sd`) and compares
the sneak-time statistic from one tick to the next.
