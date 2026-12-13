# Pumpkin Dynamics

Power generators for PumpkinSlop servers (PumpkinMC fork, plugin API v0.2).

Energy unit is **PF** (Pumpkin Flux). Dynamos share one shell: **40 PF/t**, buffer **20 000 PF**,
push **160 PF/t** (back first, then any other neighbour). Right-click opens a hopper screen
(generation, burn, fuel slot, stored energy, **RS Control**). Fuel, burn state, and RS mode
persist with the block. Magmatic / Compression tanks persist in `modkit-core`.

Parity vs Thermal Expansion 1.20: see [docs/PARITY.md](docs/PARITY.md).

## Dynamos

| Block | Fuel | Notes |
|---|---|---|
| Stirling Dynamo | Vanilla furnace fuel | Coal **16 000 PF**. Numbers frozen. |
| Magmatic Dynamo | Lava **100 000 PF / 1000 mB** | 4000 mB tank (`minecraft:lava`). Bucket use / GUI pour fills tank, empty bucket back. |
| Compression Dynamo | Honey **20 000 PF / 1000 mB** | 4000 mB tank (`pumpkin_dynamics:honey`). Bottle use / GUI pour fills tank, glass bottle back. |
| Numismatic Dynamo | Iron/copper nugget **32 000**, gold nugget **64 000**, netherite ingot **320 000** | Coin stand-ins. |
| Lapidary Dynamo | Diamond **500 000**, emerald **125 000**, lapis/quartz/amethyst/prismarine crystals **40 000** | |
| Gourmand Dynamo | Food (`nutrition × 1600`, cake **25 600**) | Stew / remainder foods rejected. |
| Disenchantment Dynamo | Enchanted gear/books (Thermal min-cost formula × 8000); XP bottle **32 000** | Books via `to-nbt` stored_enchantments. |

Sneak-right-click a dynamo with an augment to install (one of each type). Installed augments persist and drop on break.

| Augment | Effect |
|---|---|
| Dynamo Output Augment | ×2 PF/t (push 320), −15% energy from fuel |
| Dynamo Efficiency Augment | +10% energy from fuel |

Energy buffers and fluid tanks live in the `modkit-core` library plugin (reached through
`pumpkin_modkit::energy` / `pumpkin_modkit::fluid` over upstream IPC). Hopper slot 4 cycles
RS Control: Ignore / High (run when powered) / Low (run when unpowered), default Ignore.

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

- Mechanics written from scratch; art is original (`scripts/gen_item_textures.py`, no third-party assets).
- Creative tab: `pack/assets/pumpkin_dynamics/pumpkinslop/tab.json` (client reads it per namespace).
- Do not insert blocks/items in the middle of the registration list. Worlds store raw numeric
  state ids. New content **appends**.

## Dependencies

- `pumpkin-modkit` @ `1d5fb13` (modkit #18) with `default-features = false, features = ["fork"]`.
  Energy and fluids go through the `modkit-core` library plugin over IPC (energy *routes* stay
  `modkit-energy.*`; the recipient / plugin id is `"modkit-core"`). `fork` is kept only for
  fork-only host APIs the dynamo still uses: real custom block/item ids (`block-content`,
  `block-placement`, `item-content`), `plugin-block-entity` ticks, `plugin-block-neighbor-update`,
  the host `resource-pack` builder, and `player.open-gui` returning the screen sync id (upstream
  `open-gui` returns nothing, and the fuel screen is tracked by that id).
- `modkit-core.wasm` must be loaded next to `pumpkin_dynamics.wasm`; drop leftover
  `modkit-energy.wasm`. The plugin lists `"modkit-core"` in its metadata dependencies. Every
  plugin that shares energy or tanks (Jack O'Storage, pumpkin-tech pipes) must use `modkit-core`
  too. Host-side, copy `plugins/data/modkit-energy/` → `plugins/data/modkit-core/` before first
  start if upgrading.

## Build

`cargo build --release --target wasm32-wasip3` → `target/wasm32-wasip3/release/pumpkin_dynamics.wasm`.
