# Pumpkin Dynamics

Power generators for PumpkinSlop servers (PumpkinMC fork, plugin API v0.2).

## Stirling Dynamo (`pumpkin_dynamics:stirling_dynamo`)

- Right-click it with a vanilla furnace fuel (coal, charcoal, coal block, blaze rod, logs, planks,
  sticks, ...) to load the whole held stack (up to ~1.1M PF of fuel). Right-click with anything
  else (or an empty hand) to see its status on the action bar.
- Burns at **40 PF/t**; 1 burn tick of fuel = 10 PF (coal = 16 000 PF = 20 s).
- Internal buffer **20 000 PF**; pushes up to **160 PF/t**, first into the block behind it (the block
  you placed it against), then into any other neighbouring energy receiver.
- Shows `active=true` (animated firebox) while burning.

Energy buffers live in the `modkit-energy` library plugin (reached through `pumpkin_modkit::energy`
over upstream IPC), so any plugin
block with an insertable buffer receives power (for example a Jack O'Storage Controller).

## Recipes

| Output | Shape |
|---|---|
| Copper Coil | ` C ` / `CRC` / ` C ` (copper ingot, redstone) |
| Redstone Servo | `R` / `I` / `R` (redstone, iron ingot) |
| Stirling Dynamo | ` C ` / `IFI` / `ISI` (coil, iron ingot, furnace, servo) |

## Notes

- Mechanics written from scratch; art is original (drawn by script, no third-party assets).
- Fuel loaded into a dynamo is not saved across server restarts yet (the energy buffer is host-side).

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
