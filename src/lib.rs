use horizon_mod_sdk::server::{BlockPos, Args, Player, Registration, ServerMod, players, server_commands, world};
use std::collections::{HashSet, VecDeque};

/// Extra blocks one break can take. One command each; a hook may queue 64.
const MAX_EXTRA: usize = 63;
/// How far from the broken block a block may be, in each direction.
const RADIUS: i32 = 8;
/// Blocks looked at before giving up, so one break never searches for long.
const SEARCH: usize = 1500;
/// Operator level the commands run at.
const OP: u8 = 2;
/// The name the tool must have (rename it at an anvil). Exactly as written, capitals included.
const NAME: &str = "EXCAVATOR";

/// Sneak time of each player (the game counts it), the value last tick, and the change this tick.
const SETUP: [&str; 3] = [
    "scoreboard objectives add pr_sn minecraft.custom:minecraft.sneak_time",
    "scoreboard objectives add pr_sp dummy",
    "scoreboard objectives add pr_sd dummy",
];
/// Every tick: pr_sd is how much sneak time was added since the last tick (1 while sneaking).
const EACH_TICK: [&str; 3] = [
    "execute as @a run scoreboard players operation @s pr_sd = @s pr_sn",
    "execute as @a run scoreboard players operation @s pr_sd -= @s pr_sp",
    "execute as @a run scoreboard players operation @s pr_sp = @s pr_sn",
];

type P = [i32; 3];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Class {
    Pickaxe,
    Axe,
    Shovel,
}

impl Class {
    fn tool(self) -> &'static str {
        match self {
            Class::Pickaxe => "#minecraft:pickaxes",
            Class::Axe => "#minecraft:axes",
            Class::Shovel => "#minecraft:shovels",
        }
    }
}

/// `minecraft:oak_log[axis=y]` -> `minecraft:oak_log`.
fn block_id(state: &str) -> &str {
    state.split('[').next().unwrap_or(state)
}

/// The tool a block is broken with, for the blocks this mod handles.
fn class_of(id: &str) -> Option<Class> {
    let name = id.strip_prefix("minecraft:")?;
    const SOFT: [&str; 17] = [
        "dirt", "coarse_dirt", "rooted_dirt", "grass_block", "dirt_path", "podzol", "mycelium", "sand",
        "red_sand", "gravel", "clay", "snow_block", "snow", "soul_sand", "soul_soil", "mud", "farmland",
    ];
    const HARD: [&str; 11] = [
        "stone", "deepslate", "andesite", "diorite", "granite", "tuff", "netherrack", "basalt", "calcite",
        "dripstone", "terracotta",
    ];
    let log = ["_log", "_wood"].iter().any(|s| name.ends_with(s))
        || ((name.ends_with("_stem") || name.ends_with("_hyphae")) && (name.contains("crimson") || name.contains("warped")));
    if log || name.ends_with("_planks") {
        Some(Class::Axe)
    } else if name.ends_with("_ore") || name == "ancient_debris" || HARD.iter().any(|h| name.contains(h)) {
        Some(Class::Pickaxe)
    } else if SOFT.contains(&name) {
        Some(Class::Shovel)
    } else {
        None
    }
}

/// The blocks of kind `id` joined to `start` (diagonals count, within `RADIUS`), nearest first.
fn connected(get: &dyn Fn(P) -> Option<String>, start: P, id: &str) -> Vec<P> {
    let mut seen: HashSet<P> = HashSet::new();
    let mut queue: VecDeque<P> = VecDeque::new();
    let mut found = Vec::new();
    let mut looked = 0;
    seen.insert(start);
    queue.push_back(start);
    while let Some(c) = queue.pop_front() {
        for dx in -1..=1 {
            for dy in -1..=1 {
                for dz in -1..=1 {
                    let p = [c[0] + dx, c[1] + dy, c[2] + dz];
                    if (0..3).any(|i| (p[i] - start[i]).abs() > RADIUS) || !seen.insert(p) {
                        continue;
                    }
                    looked += 1;
                    if looked > SEARCH {
                        return found;
                    }
                    if get(p).is_some_and(|s| block_id(&s) == id) {
                        found.push(p);
                        if found.len() >= MAX_EXTRA {
                            return found;
                        }
                        queue.push_back(p);
                    }
                }
            }
        }
    }
    found
}

struct SneakMiner {
    ready: bool,
    off: HashSet<String>,
}

impl ServerMod for SneakMiner {
    fn init() -> Result<(Self, Registration), String> {
        Ok((
            SneakMiner { ready: false, off: HashSet::new() },
            Registration::new().command("sneakminer").on_tick().on_blocks(),
        ))
    }

    fn tick(&mut self, _tick: u64) {
        if !self.ready {
            // The objectives may already exist (the world was used before): that error does not matter.
            for line in SETUP {
                let _ = server_commands::run(line, None, OP);
            }
        }
        // The commands need a player online, so this fails until one joins; then it keeps working.
        self.ready = server_commands::run(EACH_TICK[0], None, OP).is_ok();
        for line in &EACH_TICK[1..] {
            let _ = server_commands::run(line, None, OP);
        }
    }

    fn command(&mut self, player: &Player, _name: &str, _args: &Args) -> Result<Option<String>, String> {
        let now_off = self.off.insert(player.id.clone());
        if !now_off {
            self.off.remove(&player.id);
        }
        Ok(Some(if now_off { "Sneak Miner: off".into() } else { "Sneak Miner: on".into() }))
    }

    fn block_broken(&mut self, player: &Player, pos: BlockPos, state: &str) {
        if !self.ready
            || self.off.contains(&player.id)
            || player.game_mode == players::GameMode::Creative
            || player.game_mode == players::GameMode::Spectator
        {
            return;
        }
        let id = block_id(state);
        let Some(class) = class_of(id) else {
            return;
        };
        let dimension = &player.dimension;
        let get = |p: P| world::get_block(dimension, p[0], p[1], p[2]);
        for p in connected(&get, [pos.x, pos.y, pos.z], id) {
            // Each command only runs while the player sneaks and holds the right tool named NAME.
            let line = format!(
                "execute if score @s pr_sd matches 1.. if items entity @s weapon.mainhand {}[minecraft:custom_name=\"{}\"] run setblock {} {} {} minecraft:air destroy",
                class.tool(),
                NAME,
                p[0],
                p[1],
                p[2]
            );
            if server_commands::run(&line, Some(player.id.as_str()), OP).is_err() {
                return;
            }
        }
    }
}

horizon_mod_sdk::export_server_mod!(SneakMiner);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocks_belong_to_the_right_tool() {
        assert_eq!(class_of("minecraft:oak_log"), Some(Class::Axe));
        assert_eq!(class_of("minecraft:crimson_stem"), Some(Class::Axe));
        assert_eq!(class_of("minecraft:pumpkin_stem"), None);
        assert_eq!(class_of("minecraft:iron_ore"), Some(Class::Pickaxe));
        assert_eq!(class_of("minecraft:sandstone"), Some(Class::Pickaxe));
        assert_eq!(class_of("minecraft:dirt"), Some(Class::Shovel));
        assert_eq!(class_of("minecraft:obsidian"), None);
        assert_eq!(class_of("minecraft:bedrock"), None);
    }

    #[test]
    fn takes_at_most_63_of_the_same_block_and_stays_close() {
        let get = |p: P| {
            let inside = (0..3).all(|i| (0..20).contains(&p[i]));
            inside.then(|| "minecraft:stone".to_string())
        };
        let found = connected(&get, [10, 10, 10], "minecraft:stone");
        assert_eq!(found.len(), MAX_EXTRA);
        assert!(found.iter().all(|p| (0..3).all(|i| (p[i] - 10).abs() <= 2)));
    }

    #[test]
    fn ignores_other_blocks() {
        let get = |p: P| Some(if p[0] == 11 { "minecraft:dirt" } else { "minecraft:stone[x=1]" }.to_string());
        let found = connected(&get, [10, 10, 10], "minecraft:stone");
        assert!(found.iter().all(|p| p[0] != 11));
        assert!(!found.is_empty());
    }
}
