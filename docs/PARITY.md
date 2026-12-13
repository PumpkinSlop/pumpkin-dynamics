# Thermal Series dynamo parity

Target: Thermal Expansion / Thermal Foundation **1.20** (Team CoFH).  
Ours: Pumpkin Dynamics (`pumpkin_dynamics`), energy unit **PF** (Pumpkin Flux) over `modkit-energy`.

Mapping: **1 PF = 1 RF** unless a row says otherwise. Stirling was balanced first and is the source of truth for generator rates (40 PF/t, 20,000 PF buffer, 160 PF/t push). Thermal’s dedicated Stirling coal recipe is 24,000 RF; we keep furnace-scaled **16,000 PF** (1600 burn ticks × 10 PF).

Status: `done` / `partial` / `missing` / `blocked-by-platform`.

Platform pin: PumpkinSlop/Pumpkin `d621e90ee`, `pumpkin-plugin-api` wasm32-wasip3, modkit `98d3c19` with `features = ["fork"]`. No new fork WIT/host APIs.

---

## Shared dynamo behaviour (Thermal)

All seven Thermal dynamos share this shell. Stirling already implements a subset; new dynamos reuse that subset.

| Feature | Thermal 1.20 | PF / ours | Status | Why |
|---|---|---|---|---|
| Base generation | 40 RF/t (`baseProcessTick`) | 40 PF/t | **done** (Stirling only) | Matches Thermal default |
| Internal buffer | `EnergyStorageCoFH(BASE_ENERGY≈20,000)` | 20,000 PF | **done** | Same number |
| Max extract / push | Thermal extract is ~buffer/50 (400 RF/t class) and **coil face only** | 160 PF/t, **back first, then any neighbour** | **partial** | Stirling chose 160 (4× gen). Extra neighbour push is intentional interoperability with Jack O’Storage; Thermal only emits through the coil |
| Coil / output facing | 6-way `FACING_ALL`; coil **is** the output face | Horizontal 4-way `facing`; coil is always on top; energy leaves the **back** (placement opposite) | **partial** | Adding `up`/`down` to Stirling `facing` would shift inactive state indices and scramble worlds. New dynamos keep the Stirling 4-way layout so models/screens match |
| Active visual | `active` property + animated face | `active` + 4-frame firebox | **done** | |
| Fuel pause when buffer full | Continues at **10%** rate (`minProcessTick`), wasting fuel, unless throttle augment | **Stops** when `room == 0` (no waste) | **partial** | Stirling already stops; closer to Thermal+throttle than vanilla Thermal. Full 10%-waste behaviour not copied |
| Redstone control | Ignored / Low / High via `rs_control_augment` | None | **blocked-by-platform** | `world.wit` has no received-redstone / neighbour-power query. Creeper `is-powered` is unrelated |
| Waterlogged | `WATERLOGGED` + fluid state | Not waterlogged | **blocked-by-platform** | No plugin fluid-in-block / waterlogged placement API |
| Item/fluid input sides | All sides except coil; coil input needs Transmission Coil Ducting | Player GUI slot only | **partial** | No item-pipe / fluid-duct APIs. Hoppers-into-plugin-BE not wired |
| GUI | Machine GUI: fuel, energy, augment tab, redstone/config tabs | Hopper 5-slot: gen, burn, fuel, stored, info | **partial** | Reused on purpose. No augment tab (hopper has no extra slots). `open-gui` screen id is fork-only |
| Persistence | Block entity NBT (fuel, energy, augments) | DynData JSON: pending, stored, burn_total, fuel stack | **done** for Stirling-style item fuel | Enchanted-item NBT for Disenchantment is a separate gap |
| Break drops | Block item + inventory | Block item (`SelfItem`) + fuel stack drop | **done** | |
| Energy network | Forge energy caps | `modkit-energy` IPC | **done** | |

---

## Dynamos

### Stirling Dynamo — solid furnace fuel

Thermal: `thermal:dynamo_stirling`. Ours: `pumpkin_dynamics:stirling_dynamo`.

| Piece | Thermal RF | Ours PF | Status |
|---|---|---|---|
| Exists, burns, GUI, persist, drops | yes | yes | **done** |
| Coal (dedicated recipe) | **24,000** RF | **16,000** PF (furnace 1600 × 10) | **partial** — keep Stirling numbers; do not retune |
| Charcoal | furnace-scaled / dedicated | 16,000 | **done** (furnace-scaled) |
| Coal block | 160,000 furnace-scaled (or coke recipes) | 160,000 | **done** |
| Blaze rod | 24,000 furnace-scaled | 24,000 | **done** |
| Wood / planks / sticks / wool / … | furnace burn × 10 RF | furnace burn × 10 PF | **done** (hand table; nether wood excluded) |
| Lava bucket | rejected (`hasCraftingRemainingItem`) | rejected | **done** |
| Coal coke / coke block | 40,000 / 400,000 | n/a | **missing** — no Thermal coke items |

Recipe: original coil + iron + furnace + servo (not Thermal’s RF coil + iron gears).

---

### Compression Dynamo — liquid fuels (+ coolant in older docs)

Thermal: `thermal:dynamo_compression`. Fuels per **1000 mB**:

| Fuel | Thermal RF | Ours | Status |
|---|---|---|---|
| Block | yes | not registered | **missing** |
| Creosote | 20,000 / bucket | no creosote fluid | **missing** |
| Tree oil | 100,000 | no `thermal:tree_oil` | **missing** |
| Refined biofuel | 1,000,000 | no `thermal:refined_biofuel` | **missing** |
| Refined fuel | 1,500,000 | no `thermal:refined_fuel` | **missing** |
| Coolant (1.12) | water / cryotheum | 1.20 manager is `SingleFluidFuelManager` (no coolant) | **missing** / not in 1.20 |
| Fluid tanks / ducts | yes | none | **blocked-by-platform** — no fluid-container / tank WIT. Plan: bucket/bottle in the fuel slot, mark tanks **partial** |
| Vanilla stand-in | n/a | none yet | **missing** — honey bottle is the planned creosote-scale stand-in (20,000 PF) |

---

### Magmatic Dynamo — hot fluids

Thermal: `thermal:dynamo_magmatic`.

| Fuel | Thermal RF | Ours PF | Status |
|---|---|---|---|
| Block | yes | not registered | **missing** |
| Lava | **100,000 / 1000 mB** | none yet | **missing** — plan: 100,000 PF per lava bucket, leftover empty bucket (tanks stay **partial**) |
| Blazing pyrotheum | 2,000,000 / bucket | no Thermal fluid | **missing** |
| Fluid fill from world / ducts | yes | no | **blocked-by-platform** (no fluid API) |

---

### Numismatic Dynamo — coins

Thermal: `thermal:dynamo_numismatic`. Coins are Thermal items (`forge:coins/*`).

| Fuel | Thermal RF | Ours PF | Status |
|---|---|---|---|
| Block | yes | not registered | **missing** |
| Iron coin | 32,000 | none yet | **missing** — plan: iron nugget 32,000 PF |
| Copper coin | 32,000 | none yet | **missing** — plan: copper nugget 32,000 PF |
| Gold coin | 64,000 | none yet | **missing** — plan: gold nugget 64,000 PF |
| Netherite coin | 320,000 | none yet | **missing** — plan: netherite ingot 320,000 PF (no nugget) |
| Signalum / lumium / enderium coins | 80k–160k class | n/a | **missing** — no Thermal metals |
| Emerald (1.12 numismatic) | 200,000 (1.12) | lapidary in 1.20 | n/a |

---

### Lapidary Dynamo — gems

Thermal: `thermal:dynamo_lapidary`.

| Fuel | Thermal RF | Ours PF | Status |
|---|---|---|---|
| Block | yes | not registered | **missing** |
| Diamond | 500,000 | none yet | **missing** — plan: 500,000 PF |
| Emerald | 125,000 | none yet | **missing** — plan: 125,000 PF |
| Lapis / quartz / amethyst / prismarine crystals | 40,000 | none yet | **missing** — plan: 40,000 PF each |
| Ruby / sapphire | 125,000 | n/a | **missing** — no those gems |

---

### Disenchantment Dynamo — enchanted items / books

Thermal: `thermal:dynamo_disenchantment`.

Energy from enchantments:

```
energy += enchant.getMinCost(level)   // per enchant
energy += n*(n+1)/2                   // combo
energy *= 8000                        // DEFAULT_ENERGY/2
```

Plus dedicated **experience bottle = 32,000 RF**.

| Piece | Status | Why |
|---|---|---|
| Block | **missing** | Not in this pass |
| Experience bottle | **missing** | Would be a static fuel; held with the dynamo |
| Enchanted tools / books | **partial / blocked-by-platform mix** | WIT `item-stack.get-enchantments` **exists**, so reading levels is possible. DynData only stores item **id + count**, so enchanted NBT would vanish on save. Full parity needs component persist (can do with `to-nbt` / `from-nbt` without new host APIs — not blocked, just not done) |
| Min-cost table | **missing** | `Enchantment` WIT enum has no `getMinCost`; would hardcode vanilla costs |

---

### Gourmand Dynamo — food

Thermal: `thermal:dynamo_gourmand`. Default 1600 RF × nutrition; ×2 beneficial effects; ×4 if saturation modifier > 1; ×2 fast food; **0** if harmful effect or crafting remainder.

| Fuel | Thermal RF | Ours PF | Status |
|---|---|---|---|
| Block | yes | not registered | **missing** |
| Cake (dedicated) | 25,600 | none yet | **missing** — plan: 25,600 PF |
| Nutrition foods | `nutrition * 1600` (+ mods) | none yet | **missing** — plan: hardcoded 1.21 foods (live `food` component is untyped bytes/NBT) |
| Remainder foods (stew, honey, soup) | rejected | n/a | plan: reject, same as Thermal |
| Thermal crop blocks (apple block, …) | dedicated recipes | n/a | **missing** |

---

## Augments (Thermal 1.20 items)

Installed in the **Augmentation** tab. Basic dynamos have slots (1.12 tiers are gone).

| Augment | Thermal effect | Status | Why |
|---|---|---|---|
| Integral Components I–III (`upgrade_augment_*`) | Base multiplier (hardened / reinforced / resonant class) | **missing** | No augment GUI slots (hopper is 5 display/fuel cells). Would need a larger `Screen` |
| Dynamo Output (`dynamo_output_augment`) | ×2 / ×4 / ×8 RF/t, **−15 / −25 / −30%** energy per fuel | **missing** | Same |
| Dynamo Fuel Efficiency (`dynamo_fuel_augment`) | **+10 / +35 / +85%** energy per fuel | **missing** | Same |
| Dynamo Throttle (`dynamo_throttle_augment`) | `minProcessTick = 0` (stop instead of 10% waste) | **missing** as an item; **done** as default (we already stop) | |
| RS Control (`rs_control_augment`) | Redstone ignore / low / high | **blocked-by-platform** | No redstone-power WIT |
| Transmission Coil Ducting (side accessibility) | Insert items/fluids through coil | **blocked-by-platform** | No sided item/fluid handlers |
| Fluid tank augment | Bigger dynamo tanks | **blocked-by-platform** | No fluid tanks |
| Item / fluid filters | Filter inserts | **missing** | No pipes |
| RF coil storage / xfer | Denied on dynamos in Thermal | n/a | |

---

## Platform gaps (do not invent WIT)

| Need | Host today | Notes |
|---|---|---|
| Custom block/item ids, placement, plugin BE ticks, pack builder, `open-gui` → screen id | Fork (`features = ["fork"]`) | Keep using; do not add more fork APIs |
| Energy buffers / push | `modkit-energy` IPC (upstream-shaped) | Done |
| Fluids / tanks / buckets-as-handlers | **absent** | Bucket-in-slot only |
| Received redstone / signal strength | **absent** | |
| Waterlogged plugin blocks | **absent** | |
| Sided item/fluid caps | **absent** | |
| Item enchantments | `get-enchantments` **present** | Persist via `to-nbt` still ours to do |
| Food / fuel components | `data-component` enum has `food`, `cooking-fuel` | Values come back as untyped payloads; unused |
| Plugin global state | `global_state!` (not `thread_local`) | Required on wasip3 |

---

## Implementation notes for this repo

- **Never insert** blocks or items in the middle of the registration list. Worlds store raw numeric state ids. New dynamos **append** after Stirling + copper coil + redstone servo.
- Stirling behaviour and numbers stay frozen.
- New dynamos must copy Stirling: 40 PF/t, 20,000 PF buffer, 160 PF/t push, hopper GUI, DynData persist, fuel drop on break, same 4-way facing.
- Compression and Magmatic fluid handling, if added without a fluid API, is **bucket/bottle-in-slot** and stays **partial**.
