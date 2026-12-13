# Thermal Series dynamo parity

Target: Thermal Expansion / Thermal Foundation **1.20** (Team CoFH).  
Ours: Pumpkin Dynamics (`pumpkin_dynamics`), energy unit **PF** (Pumpkin Flux) over `modkit-core`.

Mapping: **1 PF = 1 RF** unless a row says otherwise. Stirling was balanced first and is the source of truth for generator rates (40 PF/t, 20,000 PF buffer, 160 PF/t push). Thermal’s dedicated Stirling coal recipe is 24,000 RF; we keep furnace-scaled **16,000 PF** (1600 burn ticks × 10 PF).

Status: `done` / `partial` / `missing` / `blocked-by-platform`.

Platform pin: PumpkinSlop/Pumpkin `d621e90ee`, `pumpkin-plugin-api` wasm32-wasip3, modkit `1d5fb13` (PR #18) with `features = ["fork"]`. No new fork WIT/host APIs. Library plugin id `"modkit-core"` (energy IPC routes still `modkit-energy.*`).

---

## Shared dynamo behaviour (Thermal)

All seven Thermal dynamos share this shell. Stirling already implements a subset; new dynamos reuse that subset.

| Feature | Thermal 1.20 | PF / ours | Status | Why |
|---|---|---|---|---|
| Base generation | 40 RF/t (`baseProcessTick`) | 40 PF/t | **done** (seven dynamos) | Matches Thermal default |
| Internal buffer | `EnergyStorageCoFH(BASE_ENERGY≈20,000)` | 20,000 PF | **done** | Same number |
| Max extract / push | Thermal extract is ~buffer/50 (400 RF/t class) and **coil face only** | 160 PF/t, **back first, then any neighbour** | **partial** | Stirling chose 160 (4× gen). Extra neighbour push is intentional interoperability with Jack O’Storage; Thermal only emits through the coil |
| Coil / output facing | 6-way `FACING_ALL`; coil **is** the output face | Horizontal 4-way `facing`; coil is always on top; energy leaves the **back** (placement opposite) | **partial** | Adding `up`/`down` to Stirling `facing` would shift inactive state indices and scramble worlds. New dynamos keep the Stirling 4-way layout so models/screens match |
| Active visual | `active` property + animated face | `active` + 4-frame firebox | **done** | |
| Fuel pause when buffer full | Continues at **10%** rate (`minProcessTick`), wasting fuel, unless throttle augment | **Stops** when `room == 0` (no waste) | **partial** | Stirling already stops; closer to Thermal+throttle than vanilla Thermal. Full 10%-waste behaviour not copied |
| Redstone control | Ignored / Low / High via `rs_control_augment` | Ignore / High / Low on every dynamo (default Ignore) | **done** | Hopper slot 4 cycles the mode (lever / torch / dust). Persist `rs` in DynData (`"high"` / `"low"`; omit = Ignore). Recheck `modkit-core` `redstone::is_powered` on tick and `plugin-block-neighbor-update`. No augment item (Thermal's RS Control I is built-in) |
| Waterlogged | `WATERLOGGED` + fluid state | Not waterlogged | **blocked-by-platform** | No plugin fluid-in-block / waterlogged placement API |
| Item/fluid input sides | All sides except coil; coil input needs Transmission Coil Ducting | Player GUI slot; Magmatic/Compression also `modkit-core` tank inserts | **partial** | pumpkin-tech fluid pipes can insert into the shared tank. No item pipes. Hoppers-into-plugin-BE not wired. No coil-ducting / sided faces |
| GUI | Machine GUI: fuel, energy, augment tab, redstone/config tabs | Hopper 5-slot: gen, burn, fuel, stored, **RS Control** | **partial** | Reused on purpose. Slot 4 is RS, not a dump slot. No augment tab (hopper has no extra slots). Output/efficiency I install by sneak-RMB. `open-gui` screen id is fork-only |
| Persistence | Block entity NBT (fuel, energy, augments, tanks) | DynData JSON: pending, stored, burn_total, fuel stack (+ `enchants`), `output`/`efficiency`, `rs`. Tanks in `modkit-core` | **done** for item fuel, leftover buckets/bottles, Disenchantment enchants list, I-tier augments, RS mode, Magmatic/Compression tanks | Books restore via `add-enchantment` (Enchantments, not StoredEnchantments) — **partial** |
| Break drops | Block item + inventory; **no fluid drop** | Block item (`SelfItem`) + fuel stack + installed augments; tank unregistered, fluid discarded | **done** | RAM first; if the dynamo was never ticked into memory, read `DynData` from the block-entity NBT. `fluid::remove` only when the break is not cancelled |
| Energy network | Forge energy caps | `modkit-core` IPC (routes `modkit-energy.*`) | **done** | |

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

Thermal: `thermal:dynamo_compression`. Ours: `pumpkin_dynamics:compression_dynamo`. Fuels per **1000 mB**:

| Fuel | Thermal RF | Ours | Status |
|---|---|---|---|
| Block | yes | registered, GUI, persist, drops, 4000 mB tank | **partial** — honey stand-in tank, same 40/20k/160 shell as Stirling |
| Creosote | 20,000 / bucket | no creosote fluid | **missing** |
| Tree oil | 100,000 | no `thermal:tree_oil` | **missing** |
| Refined biofuel | 1,000,000 | no `thermal:refined_biofuel` | **missing** |
| Refined fuel | 1,500,000 | no `thermal:refined_fuel` | **missing** |
| Coolant (1.12) | water / cryotheum | 1.20 manager is `SingleFluidFuelManager` (no coolant) | **missing** / not in 1.20 |
| Fluid tanks / ducts | yes | **4000 mB** `pumpkin_dynamics:honey` via `modkit-core` | **partial** — tank + bottle pour (1000 mB, leftover glass). pumpkin-tech pipes insert the same tank. No Thermal creosote/oils. Break drops no fluid |
| Vanilla stand-in | n/a | **honey bottle 20,000 PF / 1000 mB**, leftover glass bottle | **partial** — creosote-scale; extra bottles drop leftover glass into the world |

---

### Magmatic Dynamo — hot fluids

Thermal: `thermal:dynamo_magmatic`. Ours: `pumpkin_dynamics:magmatic_dynamo`.

| Fuel | Thermal RF | Ours PF | Status |
|---|---|---|---|
| Block | yes | registered, GUI, persist, drops, 4000 mB lava tank | **partial** — lava tank, same shell as Stirling; no pyrotheum |
| Lava | **100,000 / 1000 mB** | **100,000 PF / 1000 mB** (100 PF/mB), leftover empty bucket | **done** — tank via `modkit-core`; bucket use / GUI pour fills 1000 mB |
| Blazing pyrotheum | 2,000,000 / bucket | no Thermal fluid | **missing** |
| Fluid fill from world / ducts | yes | ducts **partial**; world source **missing** | **partial** — pumpkin-tech pipes insert `minecraft:lava` into the tank. No world-lava pickup |

---

### Numismatic Dynamo — coins

Thermal: `thermal:dynamo_numismatic`. Ours: `pumpkin_dynamics:numismatic_dynamo`. Coins are Thermal items (`forge:coins/*`); we use vanilla nuggets.

| Fuel | Thermal RF | Ours PF | Status |
|---|---|---|---|
| Block | yes | registered, GUI, persist, drops | **partial** — nugget stand-ins, not Thermal coin items |
| Iron coin | 32,000 | iron nugget **32,000** | **partial** |
| Copper coin | 32,000 | copper nugget **32,000** | **partial** |
| Gold coin | 64,000 | gold nugget **64,000** | **partial** |
| Netherite coin | 320,000 | netherite ingot **320,000** (no nugget) | **partial** |
| Signalum / lumium / enderium coins | 80k–160k class | n/a | **missing** — no Thermal metals |
| Emerald (1.12 numismatic) | 200,000 (1.12) | lapidary in 1.20 | n/a |

---

### Lapidary Dynamo — gems

Thermal: `thermal:dynamo_lapidary`. Ours: `pumpkin_dynamics:lapidary_dynamo`.

| Fuel | Thermal RF | Ours PF | Status |
|---|---|---|---|
| Block | yes | registered, GUI, persist, drops | **done** for vanilla gem list |
| Diamond | 500,000 | **500,000** | **done** |
| Emerald | 125,000 | **125,000** | **done** |
| Lapis / quartz / amethyst / prismarine crystals | 40,000 | **40,000** each | **done** |
| Ruby / sapphire | 125,000 | n/a | **missing** — no those gems |

---

### Disenchantment Dynamo — enchanted items / books

Thermal: `thermal:dynamo_disenchantment`. Ours: `pumpkin_dynamics:disenchantment_dynamo`.

Energy from enchantments:

```
energy += enchant.getMinCost(level)   // per enchant
energy += n*(n+1)/2                   // combo
energy *= 8000                        // DEFAULT_ENERGY/2
```

Plus dedicated **experience bottle = 32,000 RF**.

| Piece | Thermal RF | Ours PF | Status |
|---|---|---|---|
| Block | yes | registered, GUI, persist, drops | **done** (same 40/20k/160 shell; appended after Gourmand) |
| Experience bottle | **32,000** | **32,000** | **done** |
| Enchanted tools / gear | formula | same formula; `get-enchantments` | **partial** — WIT enum only (no custom enchants). Persist as `enchants` id:level list in DynData |
| Enchanted books | formula | same formula; `to-nbt` `minecraft:stored_enchantments` (incl. nested `levels`) | **partial** — books restore with `add-enchantment` (Enchantments component, not StoredEnchantments) |
| Min-cost table | `Enchantment.getMinCost(level)` | hardcoded vanilla 1.20/1.21 table in `disenchant.rs` | **done** for WIT-known enchants; unknown ids burn `level` |

---

### Gourmand Dynamo — food

Thermal: `thermal:dynamo_gourmand`. Ours: `pumpkin_dynamics:gourmand_dynamo`. Default 1600 RF × nutrition; ×2 beneficial effects; ×4 if saturation modifier > 1; ×2 fast food; **0** if harmful effect or crafting remainder.

| Fuel | Thermal RF | Ours PF | Status |
|---|---|---|---|
| Block | yes | registered, GUI, persist, drops | **partial** — hardcoded 1.21 foods (live `food` component is untyped) |
| Cake (dedicated) | 25,600 | **25,600** | **done** |
| Nutrition foods | `nutrition * 1600` (+ mods) | same formula | **partial** — listed vanilla foods only |
| Remainder foods (stew, honey, soup) | rejected | rejected | **done** |
| Thermal crop blocks (apple block, …) | dedicated recipes | n/a | **missing** |

---

## Augments (Thermal 1.20 items)

Installed in the **Augmentation** tab. Basic dynamos have slots (1.12 tiers are gone).

| Augment | Thermal effect | Status | Why |
|---|---|---|---|
| Integral Components I–III (`upgrade_augment_*`) | Base multiplier (hardened / reinforced / resonant class) | **missing** | No augment GUI slots (hopper is 5 display/fuel cells). Would need a larger `Screen` |
| Dynamo Output (`dynamo_output_augment`) | ×2 / ×4 / ×8 RF/t, **−15 / −25 / −30%** energy per fuel | **partial** — I only (`pumpkin_dynamics:output_augment`): **×2 PF/t** and push 160→320, **−15%** energy per fuel. Sneak-RMB to install (one of this type). Persist + drop on break. GUI title/tooltip. No II/III |
| Dynamo Fuel Efficiency (`dynamo_fuel_augment`) | **+10 / +35 / +85%** energy per fuel | **partial** — I only (`pumpkin_dynamics:efficiency_augment`): **+10%**. Same sneak-RMB / persist / drop / GUI. Combined with output I: `value × 85/100 × 110/100` (16,000 → 14,960) |
| Dynamo Throttle (`dynamo_throttle_augment`) | `minProcessTick = 0` (stop instead of 10% waste) | **missing** as an item; **done** as default (we already stop) | |
| RS Control (`rs_control_augment`) | Redstone ignore / low / high | **done** as built-in (every dynamo; hopper slot 4). No augment item | Thermal default Ignore matches. High = run when powered, Low = run when unpowered |
| Transmission Coil Ducting (side accessibility) | Insert items/fluids through coil | **blocked-by-platform** | No sided item/fluid handlers |
| Fluid tank augment | Bigger dynamo tanks | **missing** | Base Magmatic/Compression tanks are 4000 mB; no capacity augment |
| Item / fluid filters | Filter inserts | **missing** | No pipes |
| RF coil storage / xfer | Denied on dynamos in Thermal | n/a | |

---

## Platform gaps (do not invent WIT)

| Need | Host today | Notes |
|---|---|---|
| Custom block/item ids, placement, plugin BE ticks, pack builder, `open-gui` → screen id | Fork (`features = ["fork"]`) | Keep using; do not add more fork APIs |
| Energy buffers / push | `modkit-core` IPC (routes `modkit-energy.*`) | Done |
| Fluids / tanks / buckets-as-handlers | `modkit-core` tanks (mB, persist in library plugin) | Magmatic lava + Compression honey. Bucket = 1000 mB. Pipes insert the same tank |
| Received redstone / signal strength | `modkit-core` `redstone::is_powered` (neighbour block states) | Recheck on tick + neighbour-update. Custom-block *output* still absent |
| Waterlogged plugin blocks | **absent** | |
| Sided item/fluid caps | **absent** | |
| Item enchantments | `get-enchantments` **present**; `to-nbt` for stored_enchantments on books | Persist as DynData `enchants` list. Books restore via `add-enchantment` (not StoredEnchantments) |
| Food / fuel components | `data-component` enum has `food`, `cooking-fuel` | Values come back as untyped payloads; unused |
| Plugin global state | `global_state!` (not `thread_local`) | Required on wasip3 |

---

## Implementation notes for this repo

- **Never insert** blocks or items in the middle of the registration list. Worlds store raw numeric state ids. New dynamos **append** after Stirling + copper coil + redstone servo.
- Stirling behaviour and numbers stay frozen.
- New dynamos copy Stirling: 40 PF/t, 20,000 PF buffer, 160 PF/t push, hopper GUI, DynData persist, fuel drop on break, same 4-way facing.
- Compression and Magmatic burn from a **4000 mB `modkit-core` tank**. Buckets/bottles pour 1000 mB and leave the empty container. Same PF per bucket as before (lava 100k, honey 20k). Fluid is discarded on break (Thermal).
- Registration order: Stirling block+item, copper coil, redstone servo, then Magmatic → Compression → Numismatic → Lapidary → Gourmand → **Disenchantment**, then **output augment** → **efficiency augment**.
- Augments are items, not blocks. Install: sneak + right-click dynamo with the augment in hand. One of each type. Do not steal a GUI slot.
