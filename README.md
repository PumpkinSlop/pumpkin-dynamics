# Pumpkin Dynamics

Power generators for PumpkinSlop servers (PumpkinMC fork, plugin API v0.2).

Energy unit is **PF** (Pumpkin Flux). Dynamos share one shell: **40 PF/t**, buffer **20 000 PF**,
push **160 PF/t** (back first, then any other neighbour). Right-click opens a hopper screen
(generation, burn, fuel slot, stored energy, info). Fuel and burn state persist with the block.

Parity vs Thermal Expansion 1.20: see [docs/PARITY.md](docs/PARITY.md).

## Dynamos

| Block | Fuel | Notes |
|---|---|---|
| Stirling Dynamo | Vanilla furnace fuel | Coal **16 000 PF**. Numbers frozen. |
| Magmatic Dynamo | Lava bucket **100 000 PF** | Leftover empty bucket. No tanks. |
| Compression Dynamo | Honey bottle **20 000 PF** | Creosote-scale stand-in. Leftover glass bottle. |
| Numismatic Dynamo | Iron/copper nugget **32 000**, gold nugget **64 000**, netherite ingot **320 000** | Coin stand-ins. |
| Lapidary Dynamo | Diamond **500 000**, emerald **125 000**, lapis/quartz/amethyst/prismarine crystals **40 000** | |
| Gourmand Dynamo | Food (`nutrition × 1600`, cake **25 600**) | Stew / remainder foods rejected. |
| Disenchantment Dynamo | Enchanted gear/books (Thermal min-cost formula × 8000); XP bottle **32 000** | Books via `to-nbt` stored_enchantments. |

Sneak-right-click a dynamo with an augment to install (one of each type). Installed augments persist and drop on break.

| Augment | Effect |
|---|---|
| Dynamo Output Augment | ×2 PF/t (push 320), −15% energy from fuel |
| Dynamo Efficiency Augment | +10% energy from fuel |

Energy buffers live in the `modkit-energy` library plugin (reached through `pumpkin_modkit::energy`
over upstream IPC), so any plugin
block with an insertable buffer receives power (for example a Jack O'Storage Controller).

## Recipes

| Output | Shape |
|---|---|
| Copper Coil | ` C ` / `CRC` / ` C ` (copper ingot, redstone) |
| Redstone Servo | `R` / `I` / `R` (redstone, iron ingot) |
| Stirling Dynamo | ` C ` / `IFI` / `ISI` (coil, iron ingot, furnace, servo) |
| Magmatic Dynamo | same, centre `minecraft:magma_block` |
| Compression Dynamo | same, centre `minecraft:piston` |
| Numismatic Dynamo | same, centre `minecraft:gold_nugget` |
| Lapidary Dynamo | same, centre `minecraft:amethyst_shard` |
| Gourmand Dynamo | same, centre `minecraft:bread` |
| Disenchantment Dynamo | same, centre `minecraft:experience_bottle` |
| Dynamo Output Augment | ` C ` / `RSR` / ` C ` (coil, redstone block, servo) |
| Dynamo Efficiency Augment | ` C ` / `GSG` / ` C ` (coil, gold ingot, servo) |

## Notes

- Mechanics written from scratch; art is original (drawn by script, no third-party assets).
- Do not insert blocks/items in the middle of the registration list. Worlds store raw numeric
  state ids. New content **appends**.

## Dependencies

- `pumpkin-modkit` @ `98d3c19` (modkit #15/#16) with `default-features = false, features = ["fork"]`.
  Energy itself no longer needs the fork: it goes through the `modkit-energy` library plugin over
  IPC. `fork` is kept only for fork-only host APIs the dynamo still uses: real custom block/item ids
  (`block-content`, `block-placement`, `item-content`), `plugin-block-entity` ticks, the host
  `resource-pack` builder, and `player.open-gui` returning the screen sync id (upstream `open-gui`
  returns nothing, and the fuel screen is tracked by that id).
- `modkit-energy.wasm` must be loaded next to `pumpkin_dynamics.wasm`; the plugin lists
  `"modkit-energy"` in its metadata dependencies. Every plugin that shares energy (for example
  Jack O'Storage) must use `modkit-energy` too, or power will not flow between them.

## Build

`cargo build --release --target wasm32-wasip3` → `target/wasm32-wasip3/release/pumpkin_dynamics.wasm`.
