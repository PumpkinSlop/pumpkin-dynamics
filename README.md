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

Energy buffers live in the host's shared energy registry (`pumpkin_modkit::energy`), so any plugin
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

## Build

`cargo build --release --target wasm32-wasip2` → `target/wasm32-wasip2/release/pumpkin_dynamics.wasm`.
