//! Host wiring (wasm only).

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Arc;

use pumpkin_modkit::energy::{self, Buffer};
use pumpkin_modkit::fluid::{self, Tank};
use pumpkin_modkit::item::Icon;
use pumpkin_modkit::redstone;
use pumpkin_plugin_api::events::{
    BlockBreakEvent, BlockPlaceEvent, EventHandler, EventRef, InventoryClickEvent,
    InventoryCloseEvent, PlayerInteractEvent, PlayerJoinEvent, PluginBlockEntityTickEvent,
    PluginBlockNeighborUpdateEvent,
};
use pumpkin_plugin_api::gui::Gui;
use pumpkin_plugin_api::host::block_content::{
    self, BlockBox, BlockDefinition, BlockDrops, BlockProperty, BlockShape, PropertyKind,
    PropertyValue,
};
use pumpkin_plugin_api::host::block_placement::{self, PlacementRule, PlacementSource};
use pumpkin_plugin_api::host::event::EventPriority;
use pumpkin_plugin_api::host::item_content::{self, ItemDefinition};
use pumpkin_plugin_api::inventory::Inventory;
use pumpkin_plugin_api::player::Player;
use pumpkin_plugin_api::plugin_block_entity;
use pumpkin_plugin_api::resource_pack;
use pumpkin_plugin_api::world::{BlockFlags, BlockPos, World};
use pumpkin_plugin_api::{
    Context, Enchantment, Ingredient, ItemStack, Plugin, PluginMetadata, Result, Screen, Server,
    ShapedRecipeBuilder, TextComponent,
    common::{ClickType, GameMode, Hand, NbtEntry, NbtTag, NbtTree},
    events_wit::InteractAction,
    permissions,
};

use crate::augments;
use crate::content;
use crate::fuel;
use crate::fuel::FuelStack;
use crate::kinds::Kind;
use crate::rs;
use crate::tanks;

#[derive(Clone, PartialEq, Eq, Hash)]
struct Key {
    world: Arc<str>,
    x: i32,
    y: i32,
    z: i32,
}

impl Key {
    fn new(world: &World, pos: BlockPos) -> Self {
        Self {
            world: Arc::from(energy::world_id(world)),
            x: pos.x,
            y: pos.y,
            z: pos.z,
        }
    }
}

#[derive(Default)]
struct Dynamo {
    kind: Kind,
    /// Fuel energy waiting to burn (PF).
    pending: i64,
    /// Energy value of the item being burnt (PF), for the progress readout.
    burn_total: i64,
    /// The fuel slot of the screen.
    slot: fuel::FuelSlot,
    /// Saved data was read back (or the block is new).
    restored: bool,
    /// Saved buffer energy still to hand to the host buffer on the next tick.
    energy_to_give: i64,
    /// Ticks since the last save, and what was last saved.
    since_save: u32,
    since_ui: u32,
    saved: Option<fuel::Saved>,
    /// What the open screens last showed.
    ui_last: Option<View>,
    /// Installed augments.
    augments: augments::Installed,
    /// Thermal RS Control: Ignore / High / Low.
    rs: rs::Mode,
    /// Last neighbour-power sample (updated on tick and neighbour hook).
    powered: bool,
    /// `modkit-core` tank was registered (place / first load). Skip per-tick `create`.
    tank_ready: bool,
    /// Last tank snapshot for GUI ticks. Invalidated when we pour or extract.
    tank_snap: Option<Tank>,
    tank_fresh: bool,
}

/// Everything the screen shows.
#[derive(Clone, PartialEq, Eq)]
struct View {
    kind: Kind,
    pending: i64,
    burn_total: i64,
    stored: i64,
    slot: fuel::FuelSlot,
    augments: augments::Installed,
    rs: rs::Mode,
    powered: bool,
    tank: Option<Tank>,
}

/// An open dynamo screen.
struct Session {
    key: Key,
    inv: Inventory,
}

#[derive(Default)]
struct State {
    /// `base_state_id` and `state_count` per dynamo registry key.
    ranges: HashMap<String, (u32, u32)>,
    dynamos: HashMap<Key, Dynamo>,
    /// Open screens by (player uuid high, low, window id).
    sessions: HashMap<(u64, u64, u8), Session>,
    /// Last screen open per player, to ignore the per-hand duplicate interact events.
    recent_opens: HashMap<(u64, u64), (Key, std::time::Instant)>,
    pack_sha1: String,
    pack_url: String,
}

pumpkin_modkit::global_state! {
    static STATE: RefCell<State> = RefCell::new(State::default());
}

struct DynamicsPlugin;

impl Plugin for DynamicsPlugin {
    fn new() -> Self {
        Self
    }

    fn metadata(&self) -> PluginMetadata {
        PluginMetadata {
            name: content::NAMESPACE.into(),
            version: crate::VERSION.into(),
            authors: vec!["PumpkinSlop".into()],
            description: "Pumpkin Dynamics: Thermal-style dynamos and sneak-install augments."
                .into(),
            dependencies: vec![energy::PLUGIN_ID.into()],
            permissions: vec![
                permissions::FS_READ_DATA.into(),
                permissions::FS_WRITE_DATA.into(),
                "registry.blocks".into(),
                "registry.items".into(),
            ],
        }
    }

    async fn on_load(&self, context: Context) -> Result<()> {
        register_content()?;
        let mut recipes = 0;
        for (id, out, count, rows, keys) in content::RECIPES {
            let mut b = ShapedRecipeBuilder::new(*id, ItemStack::new(out, *count))
                .pattern(rows.iter().copied());
            for (c, item) in *keys {
                b = b.key(*c, Ingredient::item(*item));
            }
            match b.register_to_context(&context).await {
                Ok(()) => recipes += 1,
                Err(e) => tracing::warn!(id, error = ?e, "dynamics recipe failed"),
            }
        }
        build_pack().await?;
        context.register_event_handler::<BlockPlaceEvent, _>(OnPlace, EventPriority::Normal, true);
        context.register_event_handler::<PlayerInteractEvent, _>(
            OnInteract,
            EventPriority::Normal,
            true,
        );
        // pumpkin-core EventPriority: Highest runs first, Lowest last
        // (`Ord` + "lower values execute first"). Protect/teams cancel at High.
        // Lowest sees that cancellation. Dispatch currently walks registration
        // order, but Lowest is the documented after-protection slot.
        context.register_event_handler::<BlockBreakEvent, _>(OnBreak, EventPriority::Lowest, true);
        context.register_event_handler::<InventoryClickEvent, _>(
            OnClick,
            EventPriority::High,
            true,
        );
        context.register_event_handler::<InventoryCloseEvent, _>(
            OnClose,
            EventPriority::Normal,
            false,
        );
        context.register_event_handler::<PluginBlockEntityTickEvent, _>(
            OnTick,
            EventPriority::Normal,
            false,
        );
        context.register_event_handler::<PlayerJoinEvent, _>(OnJoin, EventPriority::Normal, false);
        // Same WIT event as `redstone::install_neighbor_hook`. We register ourselves so
        // the handler has a World handle for `is_powered`.
        context.register_event_handler::<PluginBlockNeighborUpdateEvent, _>(
            OnNeighbor,
            EventPriority::Normal,
            false,
        );
        let n = STATE.with(|s| s.borrow().ranges.len());
        tracing::info!(dynamos = n, recipes, "pumpkin_dynamics loaded");
        Ok(())
    }

    async fn on_unload(&self, _context: Context) -> Result<()> {
        Ok(())
    }
}

fn definition(key: &str) -> BlockDefinition {
    BlockDefinition {
        key: key.into(),
        // Sorted by name: `active`, then `facing` (see content::state_index).
        properties: vec![
            BlockProperty {
                name: "active".into(),
                kind: PropertyKind::Boolean,
            },
            BlockProperty {
                name: "facing".into(),
                kind: PropertyKind::Enumeration(
                    content::FACINGS.iter().map(|f| (*f).into()).collect(),
                ),
            },
        ],
        default_state: vec![
            PropertyValue {
                name: "active".into(),
                value: "false".into(),
            },
            PropertyValue {
                name: "facing".into(),
                value: "north".into(),
            },
        ],
        hardness: 2.0,
        blast_resistance: 6.0,
        requires_correct_tool: false,
        sound_type: "metal".into(),
        luminance: 0,
        // Not a full cube (see `shape`): it must not hide the faces of its neighbours.
        can_occlude: false,
        replaceable: false,
        map_color: 0,
        collision_shape: shape(),
        selection_shape: shape(),
        shape_parts: vec![],
        connect_rules: vec![],
        drops: BlockDrops::SelfItem,
        tags: vec!["minecraft:mineable/pickaxe".into()],
    }
}

/// The model's footprint: the 10/16 high base and the coil on top of it.
fn shape() -> BlockShape {
    BlockShape::Boxes(vec![
        BlockBox {
            min_x: 0.0,
            min_y: 0.0,
            min_z: 0.0,
            max_x: 1.0,
            max_y: 10.0 / 16.0,
            max_z: 1.0,
        },
        BlockBox {
            min_x: 3.0 / 16.0,
            min_y: 10.0 / 16.0,
            min_z: 3.0 / 16.0,
            max_x: 13.0 / 16.0,
            max_y: 1.0,
            max_z: 13.0 / 16.0,
        },
    ])
}

fn register_dynamo(kind: Kind) -> Result<()> {
    let key = kind.key();
    block_content::register_block(&definition(key)).map_err(|e| format!("block {key}: {e}"))?;
    block_placement::set_block_placement_rules(
        key,
        &[PlacementRule {
            property: "facing".into(),
            source: PlacementSource::HorizontalFacing,
            opposite: true,
        }],
    )
    .map_err(|e| format!("placement {key}: {e}"))?;
    plugin_block_entity::register_type(key, true).map_err(|e| format!("be {key}: {e}"))?;
    item_content::register_item(&ItemDefinition {
        key: key.into(),
        components: vec![],
        max_stack_size: None,
    })
    .map_err(|e| format!("item {key}: {e}"))?;
    block_content::set_block_item(key, key).map_err(|e| format!("block item {key}: {e}"))?;
    let entry = block_content::get_registered_blocks()
        .into_iter()
        .find(|e| e.key == key)
        .ok_or_else(|| format!("{key} missing after registration"))?;
    STATE.with(|s| {
        s.borrow_mut()
            .ranges
            .insert(key.into(), (entry.base_state_id, entry.state_count));
    });
    Ok(())
}

fn register_content() -> Result<()> {
    // Stirling first, then the two crafting parts, then extra dynamos. Never insert.
    register_dynamo(Kind::Stirling)?;
    for name in content::ITEMS {
        item_content::register_item(&ItemDefinition {
            key: (*name).into(),
            components: vec![],
            max_stack_size: None,
        })
        .map_err(|e| format!("item {name}: {e}"))?;
    }
    for kind in Kind::EXTRA {
        register_dynamo(kind)?;
    }
    for kind in augments::Kind::EXTRA {
        item_content::register_item(&ItemDefinition {
            key: kind.key().into(),
            components: vec![],
            max_stack_size: None,
        })
        .map_err(|e| format!("item {}: {e}", kind.key()))?;
    }
    Ok(())
}

async fn build_pack() -> Result<()> {
    let builder = resource_pack::create_builder();
    for (path, data) in crate::pack::PACK_FILES {
        if path.starts_with("assets/") || *path == "pack.mcmeta" {
            builder
                .add_asset(path, data)
                .map_err(|e| format!("pack {path}: {e}"))?;
        }
    }
    let built = builder
        .build()
        .await
        .map_err(|e| format!("pack build: {e}"))?;
    tracing::info!(sha1 = %built.sha1, url = %built.url, "pumpkin_dynamics pack built");
    STATE.with(|s| {
        let mut st = s.borrow_mut();
        st.pack_sha1 = built.sha1;
        st.pack_url = built.url;
    });
    Ok(())
}

/// `(kind, active, facing)` at `pos`, if it is a dynamo.
fn dynamo_at(world: &World, pos: BlockPos) -> Option<(Kind, bool, usize)> {
    let id = world.get_block_state_id(pos) as u32;
    STATE.with(|s| {
        for (key, (base, count)) in &s.borrow().ranges {
            if *count > 0 && id >= *base && id < *base + *count {
                let kind = Kind::from_key(key)?;
                let (active, facing) = content::decode_index(id - *base);
                return Some((kind, active, facing));
            }
        }
        None
    })
}

fn range_base(kind: Kind) -> Option<u32> {
    STATE.with(|s| s.borrow().ranges.get(kind.key()).map(|r| r.0))
}

/// modkit's own `BlockPos` (used by the `modkit-core` client) from the host position.
fn epos(pos: BlockPos) -> pumpkin_modkit::chunk::BlockPos {
    pumpkin_modkit::chunk::BlockPos::new(pos.x, pos.y, pos.z)
}

fn ensure_buffer_at(world: &str, pos: BlockPos, augs: augments::Installed) {
    let _ = energy::create_at(
        world,
        epos(pos),
        Buffer::new(fuel::BUFFER, augs.gen_rate(), augs.push_rate()),
    );
}

fn dynamo_live(key: &Key) -> bool {
    STATE.with(|s| s.borrow().dynamos.contains_key(key))
}

fn tank_is_ready(key: &Key) -> bool {
    STATE.with(|s| s.borrow().dynamos.get(key).is_some_and(|d| d.tank_ready))
}

fn mark_tank_ready(key: &Key) {
    STATE.with(|s| {
        if let Some(d) = s.borrow_mut().dynamos.get_mut(key) {
            d.tank_ready = true;
        }
    });
}

/// Register the fluid tank once (place / first load / first pour). Not every tick.
fn ensure_tank_once(key: &Key, pos: BlockPos, kind: Kind) {
    let Some(spec) = kind.tank() else {
        return;
    };
    if tank_is_ready(key) {
        return;
    }
    if fluid::create_at(&key.world, epos(pos), spec.capacity).is_ok() {
        mark_tank_ready(key);
    }
}

fn invalidate_tank(key: &Key) {
    STATE.with(|s| {
        if let Some(d) = s.borrow_mut().dynamos.get_mut(key) {
            d.tank_fresh = false;
        }
    });
}

/// Cached tank for tick GUI. Live `get` only after pour/extract (or first use).
fn tank_cached(key: &Key, pos: BlockPos) -> Option<Tank> {
    STATE.with(|s| {
        let mut st = s.borrow_mut();
        let d = st.dynamos.get_mut(key)?;
        if d.tank_fresh {
            return d.tank_snap.clone();
        }
        let t = tank_at(&key.world, pos);
        d.tank_snap = t.clone();
        d.tank_fresh = true;
        t
    })
}

fn rollback_extract(world: &str, at: pumpkin_modkit::chunk::BlockPos, fluid: &str, amount: i64) {
    match fluid::extract_at(world, at, Some(fluid), amount, false) {
        Ok(mv) if mv.amount == amount => {}
        Ok(mv) => tracing::warn!(
            fluid,
            want = amount,
            got = mv.amount,
            "fluid rollback extract short"
        ),
        Err(e) => tracing::warn!(
            fluid,
            want = amount,
            error = %e,
            "fluid rollback extract failed"
        ),
    }
}

fn tank_at(world: &str, pos: BlockPos) -> Option<Tank> {
    fluid::get_at(world, epos(pos)).ok().flatten()
}

fn sample_power(world: &World, pos: BlockPos) -> bool {
    redstone::is_powered(world, epos(pos))
}

fn rs_mode_of(key: &Key) -> rs::Mode {
    STATE.with(|s| {
        s.borrow()
            .dynamos
            .get(key)
            .map(|d| d.rs)
            .unwrap_or_default()
    })
}

fn set_powered(key: &Key, powered: bool) {
    STATE.with(|s| {
        if let Some(d) = s.borrow_mut().dynamos.get_mut(key) {
            d.powered = powered;
        }
    });
}

const RS_SLOT: i16 = 4;

fn to_saved(d: &Dynamo, stored: i64) -> fuel::Saved {
    fuel::Saved {
        pending: d.pending,
        stored,
        burn_total: d.burn_total,
        fuel: d.slot.clone(),
        output: d.augments.output,
        efficiency: d.augments.efficiency,
        rs: d.rs,
    }
}

fn augs_of(key: &Key) -> augments::Installed {
    STATE.with(|s| {
        s.borrow()
            .dynamos
            .get(key)
            .map(|d| d.augments)
            .unwrap_or_default()
    })
}

fn track(world: &World, pos: BlockPos, kind: Kind) {
    let key = Key::new(world, pos);
    STATE.with(|s| {
        s.borrow_mut().dynamos.entry(key).or_insert_with(|| Dynamo {
            kind,
            ..Dynamo::default()
        });
    });
}

struct OnPlace;
impl EventHandler<BlockPlaceEvent> for OnPlace {
    async fn handle(&self, _server: Server, event: EventRef<'_, BlockPlaceEvent>) {
        let Ok(ev) = event.get() else { return };
        let Some(kind) = Kind::from_key(&ev.block_placed) else {
            return;
        };
        if ev.cancelled {
            return;
        }
        let _ = ev
            .target_world
            .set_plugin_block_entity(ev.block_pos, kind.key());
        track(&ev.target_world, ev.block_pos, kind);
        let key = Key::new(&ev.target_world, ev.block_pos);
        STATE.with(|s| {
            if let Some(d) = s.borrow_mut().dynamos.get_mut(&key) {
                d.restored = true;
            }
        });
        ensure_buffer_at(&key.world, ev.block_pos, augments::Installed::default());
        ensure_tank_once(&key, ev.block_pos, kind);
    }
}

struct OnBreak;
impl EventHandler<BlockBreakEvent> for OnBreak {
    async fn handle(&self, _server: Server, event: EventRef<'_, BlockBreakEvent>) {
        let Ok(ev) = event.get() else { return };
        // Host fires this before its own cancel check. Protection plugins
        // (teams, modkit protect) set cancelled at High; we run at Lowest.
        if ev.cancelled {
            return;
        }
        let key = Key::new(&ev.target_world, ev.block_pos);
        let kind = dynamo_at(&ev.target_world, ev.block_pos).map(|(k, _, _)| k);
        let is_dynamo = kind.is_some();
        let has_tank = kind.is_some_and(|k| k.tank().is_some());
        // Unrestored RAM is an empty stub from track(); load DynData first so
        // that stub cannot skip or overwrite the real fuel/augments.
        restore_saved(&ev.target_world, ev.block_pos, &key);
        let nbt = ev.target_world.get_block_entity_nbt(ev.block_pos);
        let disk = nbt
            .and_then(|b| crate::nbt::read_dyn_data(&b))
            .and_then(|t| fuel::load_json(&t));
        let wid = energy::world_id(&ev.target_world);
        let removed = STATE.with(|s| s.borrow_mut().dynamos.remove(&key));
        if has_tank {
            let _ = fluid::remove_at(&wid, epos(ev.block_pos));
        }
        if removed.is_some() || is_dynamo {
            energy::remove(ev.target_world, epos(ev.block_pos));
        }
        if !ev.should_drop {
            return;
        }
        let ram = removed.as_ref().map(|d| to_saved(d, 0));
        let restored = removed.as_ref().is_some_and(|d| d.restored);
        let saved = fuel::break_drop(ram, restored, disk);
        let Some(saved) = saved else { return };
        let Ok(ev) = event.get() else { return };
        let at = (
            f64::from(ev.block_pos.x) + 0.5,
            f64::from(ev.block_pos.y) + 0.5,
            f64::from(ev.block_pos.z) + 0.5,
        );
        if let Some(fuel) = saved.fuel {
            let stack = to_item_stack(&fuel).await;
            let _ = ev.target_world.drop_item_naturally(at, stack).await;
        }
        let installed = augments::Installed {
            output: saved.output,
            efficiency: saved.efficiency,
        };
        if installed.output {
            let _ = ev
                .target_world
                .drop_item_naturally(at, ItemStack::new(content::OUTPUT_AUGMENT, 1))
                .await;
        }
        if installed.efficiency {
            let _ = ev
                .target_world
                .drop_item_naturally(at, ItemStack::new(content::EFFICIENCY_AUGMENT, 1))
                .await;
        }
    }
}

/// Window id of the screen's fuel slot in the hopper layout: generation, burn, FUEL, energy, output.
const FUEL_SLOT: i16 = 2;
/// Slots of the plugin-owned part of the screen (hopper).
const TOP_SLOTS: i16 = 5;

struct OnInteract;
impl EventHandler<PlayerInteractEvent> for OnInteract {
    async fn handle(&self, _server: Server, event: EventRef<'_, PlayerInteractEvent>) {
        let Ok(ev) = event.get() else { return };
        if ev.action != InteractAction::RightClickBlock {
            return;
        }
        // Sneak + augment: install. Sneak + anything else: let the click through
        // so a block in hand is placed against the dynamo.
        if ev.player.is_sneaking() {
            if try_install_augment(&ev.player, &ev.target_world, ev.clicked_pos, ev.hand).await {
                let _ = event.update(|e| e.cancelled = true);
                return;
            }
            // Sneak + fill container: pour into the tank, do not place the item.
            if let Some(pos) = ev.clicked_pos
                && let Some((kind, _, _)) = dynamo_at(&ev.target_world, pos)
            {
                let _ = ev.target_world.set_plugin_block_entity(pos, kind.key());
                track(&ev.target_world, pos, kind);
                let key = Key::new(&ev.target_world, pos);
                restore_saved(&ev.target_world, pos, &key);
                if try_fill_tank_from_hand(&ev.player, &ev.target_world, pos, kind, ev.hand).await {
                    let _ = event.update(|e| e.cancelled = true);
                }
            }
            return;
        }
        let Some(pos) = ev.clicked_pos else { return };
        let Some((kind, _, _)) = dynamo_at(&ev.target_world, pos) else {
            return;
        };
        let _ = event.update(|e| e.cancelled = true);
        let _ = ev.target_world.set_plugin_block_entity(pos, kind.key());
        track(&ev.target_world, pos, kind);
        let key = Key::new(&ev.target_world, pos);
        restore_saved(&ev.target_world, pos, &key);
        let filled =
            try_fill_tank_from_hand(&ev.player, &ev.target_world, pos, kind, ev.hand).await;
        if !filled && should_open(&ev.player, &key) {
            open_screen(&ev.player, key, pos, kind).await;
        }
    }
}

/// The interact event fires once per hand (and repeats while the button is held): open once.
fn should_open(player: &Player, key: &Key) -> bool {
    let id = player.get_id();
    let pid = (id.high, id.low);
    let now = std::time::Instant::now();
    STATE.with(|s| {
        let mut st = s.borrow_mut();
        let viewing = st
            .sessions
            .iter()
            .any(|(k, sess)| k.0 == pid.0 && k.1 == pid.1 && sess.key == *key);
        let recent = st
            .recent_opens
            .get(&pid)
            .is_some_and(|(k, at)| k == key && now.duration_since(*at) < OPEN_DEDUPE);
        st.recent_opens.insert(pid, (key.clone(), now));
        !viewing && !recent
    })
}

const OPEN_DEDUPE: std::time::Duration = std::time::Duration::from_millis(400);

async fn open_screen(player: &Player, key: Key, pos: BlockPos, kind: Kind) {
    let augs = STATE.with(|s| {
        s.borrow()
            .dynamos
            .get(&key)
            .map(|d| d.augments)
            .unwrap_or_default()
    });
    let title = augs.title(kind.title());
    let gui = Gui::new(Screen::Hopper, TextComponent::text(&title));
    // Every click is handled in OnClick (cancelled and applied by hand).
    gui.set_allow_grab_items(true).await;
    gui.set_allow_put_items(true).await;
    let inv = gui.get_inventory().await;
    let view = view_of(player.get_world(), pos, &key, kind);
    render(&inv, &view).await;
    let screen_id = player.open_gui(gui).await;
    let id = player.get_id();
    STATE.with(|s| {
        let mut st = s.borrow_mut();
        if let Some(d) = st.dynamos.get_mut(&key) {
            d.ui_last = Some(view);
        }
        st.sessions
            .insert((id.high, id.low, screen_id), Session { key, inv });
    });
    player.get_inventory().sync();
}

/// Current numbers of the dynamo at `pos`.
fn view_of(world: World, pos: BlockPos, key: &Key, kind: Kind) -> View {
    let wid = energy::world_id(&world);
    let tank = kind.tank().and_then(|_| tank_at(&wid, pos));
    let stored = energy::get_at(&wid, epos(pos)).map_or(0, |b| b.stored);
    STATE.with(|s| {
        s.borrow().dynamos.get(key).map_or(
            View {
                kind,
                pending: 0,
                burn_total: 0,
                stored,
                slot: None,
                augments: augments::Installed::default(),
                rs: rs::Mode::Ignore,
                powered: false,
                tank: tank.clone(),
            },
            |d| View {
                kind: d.kind,
                pending: d.pending,
                burn_total: d.burn_total,
                stored,
                slot: d.slot.clone(),
                augments: d.augments,
                rs: d.rs,
                powered: d.powered,
                tank: tank.clone(),
            },
        )
    })
}

/// Paints the screen: readouts in the outer slots, the fuel stack in the middle.
async fn render(inv: &Inventory, v: &View) {
    let full = v.stored >= fuel::BUFFER;
    let burning = v.pending > 0;
    let rate = v.augments.gen_rate();
    let generating = if burning && !full {
        rate.min(v.pending)
    } else {
        0
    };
    let rs_ok = v.rs.allows(v.powered);
    let tank_fuel = v.tank.as_ref().is_some_and(|t| !t.is_empty());
    let (gen_name, gen_state) = if !rs_ok {
        (
            "Generating 0 PF/t".to_owned(),
            match v.rs {
                rs::Mode::High => "Paused: redstone High (need signal)",
                rs::Mode::Low => "Paused: redstone Low (need no signal)",
                rs::Mode::Ignore => "Paused: redstone",
            },
        )
    } else if generating > 0 {
        (format!("Generating {generating} PF/t"), "Burning fuel")
    } else if burning {
        (
            "Generating 0 PF/t".to_owned(),
            "Paused: energy buffer is full",
        )
    } else if v.slot.is_some() || tank_fuel {
        ("Generating 0 PF/t".to_owned(), "Starting up")
    } else {
        ("Generating 0 PF/t".to_owned(), v.kind.empty_prompt())
    };
    let gen_icon = Icon::new("minecraft:redstone")
        .name(gen_name)
        .lore(gen_state)
        .lore(format!("Burns {rate} PF/t while fueled"));

    let pct = fuel::burn_percent(v.pending, v.burn_total);
    let mut burn_icon = if burning {
        Icon::new("minecraft:blaze_powder")
            .name(format!("Burn progress {pct}%"))
            .lore(fuel::bar(pct, 100, 20))
            .lore(format!(
                "{}s left on this item",
                v.pending / rate.max(1) / 20
            ))
    } else {
        Icon::new("minecraft:gunpowder")
            .name("Burn progress: idle")
            .lore(fuel::bar(0, 100, 20))
    };
    if let Some(t) = &v.tank {
        let name = if t.fluid.is_empty() {
            "empty".to_owned()
        } else {
            t.fluid.clone()
        };
        burn_icon = burn_icon.lore(format!(
            "Tank {} {} / {} mB",
            name,
            fuel::group(t.amount),
            fuel::group(t.capacity)
        ));
    }

    let energy_icon = Icon::new("minecraft:redstone_block")
        .name(format!(
            "Stored {} / {} PF",
            fuel::group(v.stored),
            fuel::group(fuel::BUFFER)
        ))
        .lore(fuel::bar(v.stored, fuel::BUFFER, 20))
        .lore(format!("{}% full", v.stored * 100 / fuel::BUFFER));

    let extra = v.augments.label();
    let powered = if v.powered { "powered" } else { "unpowered" };
    let mut out = Icon::new(v.rs.icon())
        .name(format!("RS Control: {} ({powered})", v.rs.label()))
        .lore("Click to cycle Ignore / High / Low")
        .lore(format!("Pushes up to {} PF/t", v.augments.push_rate()))
        .lore("Out of the back, then to any other neighbour")
        .lore(v.kind.fuel_hint());
    if !extra.is_empty() {
        out = out.lore(format!("Augments: {extra} (sneak-use to install)"));
    }
    let out_icon = out;

    inv.set_item(0, Some(gen_icon.to_stack().await)).await;
    inv.set_item(1, Some(burn_icon.to_stack().await)).await;
    match &v.slot {
        Some(fuel) => {
            inv.set_item(FUEL_SLOT as u32, Some(to_item_stack(fuel).await))
                .await;
        }
        None => inv.set_item(FUEL_SLOT as u32, None).await,
    }
    inv.set_item(3, Some(energy_icon.to_stack().await)).await;
    inv.set_item(4, Some(out_icon.to_stack().await)).await;
}

/// Reads the saved block entity data once per dynamo (fuel slot, burn state, buffer energy).
fn restore_saved(world: &World, pos: BlockPos, key: &Key) {
    let needs = STATE.with(|s| s.borrow().dynamos.get(key).is_some_and(|d| !d.restored));
    if !needs {
        return;
    }
    let saved = world
        .get_block_entity_nbt(pos)
        .and_then(|b| crate::nbt::read_dyn_data(&b))
        .and_then(|t| fuel::load_json(&t));
    STATE.with(|s| {
        if let Some(d) = s.borrow_mut().dynamos.get_mut(key) {
            d.restored = true;
            if let Some(sv) = saved {
                d.pending = sv.pending;
                d.burn_total = sv.burn_total;
                d.slot = sv.fuel.clone();
                d.energy_to_give = sv.stored;
                d.augments.output = sv.output;
                d.augments.efficiency = sv.efficiency;
                d.rs = sv.rs;
                d.saved = Some(sv);
            }
        }
    });
}

/// An item stack that is really there (the host reports an empty cursor as air).
async fn non_empty(item: Option<ItemStack>) -> Option<ItemStack> {
    let item = item?;
    if item.get_count().await == 0
        || fuel::normalize(&item.get_registry_key().await) == "minecraft:air"
    {
        None
    } else {
        Some(item)
    }
}

fn kind_of(key: &Key) -> Kind {
    STATE.with(|s| {
        s.borrow()
            .dynamos
            .get(key)
            .map_or(Kind::Stirling, |d| d.kind)
    })
}

struct OnClick;
impl EventHandler<InventoryClickEvent> for OnClick {
    async fn handle(&self, _server: Server, event: EventRef<'_, InventoryClickEvent>) {
        let Ok(ev) = event.get() else { return };
        let id = ev.player.get_id();
        let skey = (id.high, id.low, ev.screen_id);
        let Some(key) = STATE.with(|s| s.borrow().sessions.get(&skey).map(|x| x.key.clone()))
        else {
            return;
        };
        let pos = BlockPos {
            x: key.x,
            y: key.y,
            z: key.z,
        };
        let in_top = ev.slot >= 0 && ev.slot < TOP_SLOTS;
        let shift = matches!(ev.click_type, ClickType::ShiftLeft | ClickType::ShiftRight);
        if !in_top {
            // Own inventory: plain clicks are vanilla (that is how fuel gets onto the cursor).
            // Shift-click would move into the screen's slots and double-click would collect
            // from them, so those are ours.
            if matches!(ev.click_type, ClickType::DoubleClick) {
                let _ = event.update(|e| e.cancelled = true);
                return;
            }
            if !shift || ev.slot < 0 {
                return;
            }
        }
        let _ = event.update(|e| e.cancelled = true);
        let world = ev.player.get_world();
        let Some((kind, _, _)) = dynamo_at(&world, pos) else {
            return;
        };
        if in_top {
            if ev.slot == FUEL_SLOT {
                let cursor = non_empty(ev.cursor).await;
                click_fuel_slot(&ev.player, &key, kind, ev.click_type, cursor).await;
            } else if ev.slot == RS_SLOT {
                let mode = STATE.with(|s| {
                    s.borrow_mut().dynamos.get_mut(&key).map(|d| {
                        d.rs = d.rs.next();
                        d.rs
                    })
                });
                if mode.is_some_and(|m| m != rs::Mode::Ignore) {
                    set_powered(&key, sample_power(&world, pos));
                }
            }
        } else if let Some(item) = non_empty(ev.clicked_item).await {
            shift_in(&ev.player, &key, kind, ev.slot - TOP_SLOTS, item).await;
        }
        if let Some(item) = pour_slot_into_tank(&key, kind, pos) {
            give_or_drop_at_player(&ev.player, ItemStack::new(&item, 1)).await;
        }
        persist(&world, pos, kind, &key);
        refresh_session(&ev.player, skey, &key, pos).await;
        ev.player.get_inventory().sync();
    }
}

/// Repaints one open screen from the dynamo's current numbers.
async fn refresh_session(player: &Player, skey: (u64, u64, u8), key: &Key, pos: BlockPos) {
    let kind = kind_of(key);
    let view = view_of(player.get_world(), pos, key, kind);
    let session = STATE.with(|s| s.borrow_mut().sessions.remove(&skey));
    if let Some(session) = session {
        render(&session.inv, &view).await;
        STATE.with(|s| {
            let mut st = s.borrow_mut();
            if let Some(d) = st.dynamos.get_mut(key) {
                d.ui_last = Some(view);
            }
            st.sessions.insert(skey, session);
        });
    }
}

/// Click on the fuel slot: pick up, put down (all or one), swap, or shift out to the inventory.
async fn click_fuel_slot(
    player: &Player,
    key: &Key,
    kind: Kind,
    click: ClickType,
    cursor: Option<ItemStack>,
) {
    let inv = player.get_inventory();
    let slot = STATE.with(|s| s.borrow().dynamos.get(key).and_then(|d| d.slot.clone()));
    let right = matches!(click, ClickType::Right);
    match click {
        ClickType::ShiftLeft | ClickType::ShiftRight => {
            let Some(fuel) = slot else { return };
            let left = inv.give_item(to_item_stack(&fuel).await, false).await;
            let left = match left {
                Some(rest) => rest.get_count().await,
                None => 0,
            };
            set_slot(
                key,
                (left > 0).then_some(FuelStack {
                    count: left,
                    ..fuel
                }),
            );
        }
        ClickType::Left | ClickType::Right => match cursor {
            None => {
                let Some(fuel) = slot else { return };
                let take = if right {
                    fuel.count.div_ceil(2)
                } else {
                    fuel.count
                };
                let taken = STATE.with(|s| {
                    s.borrow_mut()
                        .dynamos
                        .get_mut(key)
                        .and_then(|d| fuel::slot_take(&mut d.slot, take))
                });
                if let Some(taken) = taken {
                    inv.set_cursor_item(Some(to_item_stack(&taken).await)).await;
                }
            }
            Some(held) => {
                let mut incoming = from_item_stack(&held).await;
                if kind.fuel_value_of(&incoming).is_none() {
                    return;
                }
                let have = incoming.count;
                incoming.count = if right { 1 } else { have };
                let put = STATE.with(|s| {
                    s.borrow_mut().dynamos.get_mut(key).map_or(0, |d| {
                        fuel::slot_insert_stack(&mut d.slot, incoming.clone())
                    })
                });
                if put > 0 {
                    let rest = have - put;
                    if rest == 0 {
                        inv.set_cursor_item(None).await;
                    } else {
                        held.set_count(rest).await;
                        inv.set_cursor_item(Some(held)).await;
                    }
                } else if !right
                    && let Some(old) = slot
                    && (old.item != incoming.item || old.enchants != incoming.enchants)
                    && have <= fuel::stack_limit(&incoming.item)
                {
                    set_slot(
                        key,
                        Some(FuelStack {
                            count: have,
                            ..incoming
                        }),
                    );
                    inv.set_cursor_item(Some(to_item_stack(&old).await)).await;
                }
            }
        },
        _ => {}
    }
}

fn set_slot(key: &Key, slot: fuel::FuelSlot) {
    STATE.with(|s| {
        if let Some(d) = s.borrow_mut().dynamos.get_mut(key) {
            d.slot = slot;
        }
    });
}

/// Shift-click on an inventory stack: fuel goes into the fuel slot. `rel` is the index within
/// the inventory part of the screen (0-26 main inventory, 27-35 hotbar).
async fn shift_in(player: &Player, key: &Key, kind: Kind, rel: i16, item: ItemStack) {
    let inv = player.get_inventory();
    let storage_index = if rel < 27 { rel + 9 } else { rel - 27 };
    let incoming = from_item_stack(&item).await;
    if kind.fuel_value_of(&incoming).is_none() {
        return;
    }
    let have = incoming.count;
    let put = STATE.with(|s| {
        s.borrow_mut()
            .dynamos
            .get_mut(key)
            .map_or(0, |d| fuel::slot_insert_stack(&mut d.slot, incoming))
    });
    if put == 0 {
        return;
    }
    let mut contents = inv.get_storage_contents();
    let Some(cell) = usize::try_from(storage_index)
        .ok()
        .and_then(|i| contents.get_mut(i))
    else {
        return;
    };
    if put >= have {
        *cell = None;
    } else {
        item.set_count(have - put).await;
        *cell = Some(item);
    }
    inv.set_storage_contents(contents).await;
}

struct OnClose;
impl EventHandler<InventoryCloseEvent> for OnClose {
    async fn handle(&self, _server: Server, event: EventRef<'_, InventoryCloseEvent>) {
        let Ok(ev) = event.get() else { return };
        let id = ev.player.get_id();
        STATE.with(|s| {
            s.borrow_mut()
                .sessions
                .remove(&(id.high, id.low, ev.screen_id));
        });
        // The host is already closing the screen: never close it again from here.
    }
}

/// Leftover empty container from a tick pour: watching GUI player first, else world at `at`.
async fn give_tick_leftover(
    server: &Server,
    world: &World,
    key: &Key,
    item: &str,
    at: (f64, f64, f64),
) {
    let pid = STATE.with(|s| {
        s.borrow()
            .sessions
            .iter()
            .find(|(_, sess)| sess.key == *key)
            .map(|(k, _)| (k.0, k.1))
    });
    if let Some((high, low)) = pid
        && let Some(p) = server.get_player_by_uuid(pumpkin_plugin_api::uuid::Uuid { high, low })
    {
        give_or_drop_at_player(&p, ItemStack::new(item, 1)).await;
        return;
    }
    let _ = world.drop_item_naturally(at, ItemStack::new(item, 1)).await;
}

struct OnTick;
impl EventHandler<PluginBlockEntityTickEvent> for OnTick {
    async fn handle(&self, server: Server, event: EventRef<'_, PluginBlockEntityTickEvent>) {
        let Ok(ev) = event.get() else { return };
        let Some(kind) = Kind::from_key(&ev.type_name) else {
            return;
        };
        let pos = ev.position;
        let Some((_, active, facing)) = dynamo_at(&ev.target_world, pos) else {
            return;
        };
        let key = Key::new(&ev.target_world, pos);
        track(&ev.target_world, pos, kind);
        restore_saved(&ev.target_world, pos, &key);
        ensure_tank_once(&key, pos, kind);
        let rs_mode = rs_mode_of(&key);
        let powered = if rs_mode == rs::Mode::Ignore {
            STATE.with(|s| s.borrow().dynamos.get(&key).is_some_and(|d| d.powered))
        } else {
            let p = sample_power(&ev.target_world, pos);
            set_powered(&key, p);
            p
        };
        let run = rs_mode.allows(powered);
        let augs = augs_of(&key);
        let at = epos(pos);
        let mut buffer = energy::get_at(&key.world, at);
        if buffer.is_none() {
            ensure_buffer_at(&key.world, pos, augs);
            buffer = energy::get_at(&key.world, at);
        }
        let mut buffer =
            buffer.unwrap_or_else(|| Buffer::new(fuel::BUFFER, augs.gen_rate(), augs.push_rate()));
        let to_give = STATE.with(|s| {
            s.borrow_mut()
                .dynamos
                .get_mut(&key)
                .map_or(0, |d| std::mem::take(&mut d.energy_to_give))
        });
        if to_give > 0 {
            let mut left = to_give;
            while left > 0 {
                let n = energy::give_at(&key.world, at, left);
                if n <= 0 {
                    break;
                }
                left -= n;
            }
            buffer = energy::get_at(&key.world, at).unwrap_or(buffer);
        }
        let drop_at = (
            f64::from(pos.x) + 0.5,
            f64::from(pos.y) + 0.5,
            f64::from(pos.z) + 0.5,
        );
        let mut leftover = None;
        if let Some(spec) = kind.tank() {
            leftover = pour_slot_into_tank(&key, kind, pos);
            if run && buffer.room() > 0 {
                STATE.with(|s| {
                    if let Some(d) = s.borrow_mut().dynamos.get_mut(&key)
                        && d.pending < augs.gen_rate()
                    {
                        let want = tanks::mb_for_pf(augs.gen_rate() - d.pending, spec.pf_per_mb());
                        if want > 0
                            && let Ok(mv) =
                                fluid::extract_at(&key.world, at, Some(spec.fluid), want, false)
                            && mv.amount > 0
                        {
                            let pf = tanks::apply_extracted(mv.amount, spec.pf_per_mb(), |v| {
                                augs.apply_fuel(v)
                            });
                            d.pending += pf;
                            d.burn_total = pf.max(d.burn_total);
                            d.tank_fresh = false;
                        }
                    }
                });
            }
        } else if run {
            leftover = STATE.with(|s| {
                s.borrow_mut().dynamos.get_mut(&key).and_then(|d| {
                    fuel::refuel_full(
                        &mut d.pending,
                        &mut d.burn_total,
                        &mut d.slot,
                        buffer.room(),
                        |stack| kind.fuel_value_of(stack).map(|v| augs.apply_fuel(v)),
                        |stack| kind.leftover(&stack.item).map(str::to_owned),
                    )
                    .drop
                })
            });
        }
        if let Some(item) = leftover {
            give_tick_leftover(&server, &ev.target_world, &key, &item, drop_at).await;
        }
        let pending = STATE.with(|s| s.borrow().dynamos.get(&key).map_or(0, |d| d.pending));
        let made = if run {
            fuel::generate_at(pending, buffer.room(), augs.gen_rate())
        } else {
            0
        };
        let made = if made > 0 {
            energy::give_at(&key.world, at, made)
        } else {
            0
        };
        if made > 0 {
            STATE.with(|s| {
                if let Some(d) = s.borrow_mut().dynamos.get_mut(&key) {
                    d.pending -= made;
                }
            });
        }
        let mut stored_now = if made > 0 {
            energy::get_at(&key.world, at).map_or(buffer.stored, |b| b.stored)
        } else {
            buffer.stored
        };
        if run && stored_now > 0 {
            let skip = |p: pumpkin_modkit::chunk::BlockPos| {
                STATE.with(|s| {
                    s.borrow().dynamos.contains_key(&Key {
                        world: key.world.clone(),
                        x: p.x,
                        y: p.y,
                        z: p.z,
                    })
                })
            };
            energy::push_to_neighbours_at(
                &key.world,
                at,
                Some(content::output_offset(facing)),
                augs.push_rate(),
                skip,
            );
            stored_now = energy::get_at(&key.world, at).map_or(stored_now, |b| b.stored);
        }
        let save = STATE.with(|s| {
            let mut st = s.borrow_mut();
            let d = st.dynamos.get_mut(&key)?;
            d.since_save += 1;
            if d.since_save < 40 {
                return None;
            }
            d.since_save = 0;
            let to_save = to_saved(d, stored_now);
            if d.saved.as_ref() == Some(&to_save) {
                return None;
            }
            d.saved = Some(to_save.clone());
            Some(to_save)
        });
        if let Some(to_save) = save {
            let bytes = crate::nbt::write_be(kind.key(), &fuel::save_json(&to_save));
            let _ = ev.target_world.set_block_entity_nbt(pos, &bytes);
        }
        let has_watchers = STATE.with(|s| s.borrow().sessions.values().any(|sess| sess.key == key));
        let view = has_watchers.then(|| {
            let tank = kind.tank().and_then(|_| tank_cached(&key, pos));
            STATE.with(|s| {
                s.borrow().dynamos.get(&key).map(|d| View {
                    kind: d.kind,
                    pending: d.pending,
                    burn_total: d.burn_total,
                    stored: stored_now,
                    slot: d.slot.clone(),
                    augments: d.augments,
                    rs: d.rs,
                    powered: d.powered,
                    tank,
                })
            })
        });
        if let Some(Some(view)) = view {
            // Keep open screens live (a few times a second is plenty).
            let watchers: Vec<(u64, u64, u8)> = STATE.with(|s| {
                let mut st = s.borrow_mut();
                let Some(d) = st.dynamos.get_mut(&key) else {
                    return Vec::new();
                };
                d.since_ui += 1;
                if d.ui_last.as_ref() == Some(&view) || d.since_ui < 4 {
                    return Vec::new();
                }
                d.since_ui = 0;
                d.ui_last = Some(view.clone());
                st.sessions
                    .iter()
                    .filter(|(_, sess)| sess.key == key)
                    .map(|(k, _)| *k)
                    .collect()
            });
            for skey in watchers {
                let session = STATE.with(|s| s.borrow_mut().sessions.remove(&skey));
                if let Some(session) = session {
                    render(&session.inv, &view).await;
                    STATE.with(|s| s.borrow_mut().sessions.insert(skey, session));
                }
            }
        }
        let pending = STATE.with(|s| s.borrow().dynamos.get(&key).map_or(0, |d| d.pending));
        let now_active = run && (made > 0 || (pending > 0 && buffer.room() == 0));
        if now_active != active {
            let Some(base) = range_base(kind) else {
                return;
            };
            let id = base + content::state_index(now_active, facing);
            ev.target_world
                .set_block_state(
                    pos,
                    id as u16,
                    BlockFlags::NOTIFY_LISTENERS | BlockFlags::FORCE_STATE,
                )
                .await;
        }
    }
}

struct OnNeighbor;
impl EventHandler<PluginBlockNeighborUpdateEvent> for OnNeighbor {
    async fn handle(&self, _server: Server, event: EventRef<'_, PluginBlockNeighborUpdateEvent>) {
        let Ok(ev) = event.get() else { return };
        let pos = ev.position;
        let Some((kind, _, _)) = dynamo_at(&ev.target_world, pos) else {
            return;
        };
        track(&ev.target_world, pos, kind);
        let key = Key::new(&ev.target_world, pos);
        restore_saved(&ev.target_world, pos, &key);
        if rs_mode_of(&key) == rs::Mode::Ignore {
            return;
        }
        set_powered(&key, sample_power(&ev.target_world, pos));
    }
}

struct OnJoin;
impl EventHandler<PlayerJoinEvent> for OnJoin {
    async fn handle(&self, _server: Server, event: EventRef<'_, PlayerJoinEvent>) {
        let Ok(ev) = event.get() else { return };
        let (sha1, url) =
            STATE.with(|s| (s.borrow().pack_sha1.clone(), s.borrow().pack_url.clone()));
        if sha1.is_empty() || url.is_empty() {
            return;
        }
        let Some(java) = ev.player.as_java() else {
            return;
        };
        // A different pack id from other plugins' packs, so both stay applied.
        let mut id = ev.player.get_id();
        id.high ^= 0x5044_594e_414d_4943;
        java.send_resource_pack(pumpkin_plugin_api::player::JavaResourcePack {
            id,
            url,
            hash: sha1,
            forced: false,
            prompt_message: Some(TextComponent::text("Pumpkin Dynamics textures")),
        })
        .await;
    }
}

async fn try_install_augment(
    player: &Player,
    world: &World,
    pos: Option<BlockPos>,
    hand: Hand,
) -> bool {
    let Some(pos) = pos else { return false };
    let Some((kind, _, _)) = dynamo_at(world, pos) else {
        return false;
    };
    let Some(held) = player.get_item_in_hand(hand) else {
        return false;
    };
    let name = fuel::normalize(&held.get_registry_key().await);
    let Some(akind) = augments::Kind::from_key(&name) else {
        return false;
    };
    let _ = world.set_plugin_block_entity(pos, kind.key());
    track(world, pos, kind);
    let key = Key::new(world, pos);
    restore_saved(world, pos, &key);
    let installed = STATE.with(|s| {
        s.borrow_mut()
            .dynamos
            .get_mut(&key)
            .is_some_and(|d| augments::install(&mut d.augments, akind))
    });
    if !installed {
        return false;
    }
    if augments::consume_item(player.get_gamemode() == GameMode::Creative) {
        let have = held.get_count().await;
        if have <= 1 {
            player.set_item_in_hand(hand, None).await;
        } else {
            held.set_count(have - 1).await;
            player.set_item_in_hand(hand, Some(held)).await;
        }
    }
    let augs = augs_of(&key);
    ensure_buffer_at(&key.world, pos, augs);
    persist(world, pos, kind, &key);
    true
}

/// Pour one fill container from the fuel slot into the `modkit-core` tank.
/// Returns a leftover empty container that did not fit in the slot.
fn pour_slot_into_tank(key: &Key, kind: Kind, pos: BlockPos) -> Option<String> {
    let spec = kind.tank()?;
    if !tank_is_ready(key) {
        if fluid::create_at(&key.world, epos(pos), spec.capacity).is_ok() {
            mark_tank_ready(key);
        } else {
            return None;
        }
    }
    let mut slot = STATE.with(|s| s.borrow().dynamos.get(key).map(|d| d.slot.clone()))?;
    let at = epos(pos);
    let pour = tanks::commit_bucket(
        &mut slot,
        |i| spec.is_fill_item(i),
        |i| kind.leftover(i),
        || fluid::insert_at(&key.world, at, spec.fluid, tanks::BUCKET_MB, true),
        || fluid::insert_at(&key.world, at, spec.fluid, tanks::BUCKET_MB, false),
        |n| rollback_extract(&key.world, at, spec.fluid, n),
    );
    STATE.with(|s| {
        if let Some(d) = s.borrow_mut().dynamos.get_mut(key) {
            d.slot = slot;
        }
    });
    if pour.accepted {
        invalidate_tank(key);
    }
    pour.accepted.then_some(pour.drop).flatten()
}

/// Empty-container leftover goes to the player, never the dynamo block (break can race).
async fn give_or_drop_at_player(player: &Player, stack: ItemStack) {
    let left = player.get_inventory().give_item(stack, false).await;
    if let Some(rest) = left {
        let at = player.get_position();
        let _ = player.get_world().drop_item_naturally(at, rest).await;
    }
}

async fn restore_fill_in_hand(
    player: &Player,
    hand: Hand,
    fill: &str,
    count: u8,
    leftover: Option<&str>,
) {
    let expected = if count <= 1 { leftover } else { Some(fill) };
    let held_name = match player.get_item_in_hand(hand) {
        Some(h) => Some(fuel::normalize(&h.get_registry_key().await)),
        None => None,
    };
    if tanks::hand_still_ours(held_name.as_deref(), expected) {
        player
            .set_item_in_hand(hand, Some(ItemStack::new(fill, count)))
            .await;
        return;
    }
    give_or_drop_at_player(player, ItemStack::new(fill, count)).await;
}

/// Right-click with a lava bucket / honey bottle: fill the tank, return the empty container.
async fn try_fill_tank_from_hand(
    player: &Player,
    world: &World,
    pos: BlockPos,
    kind: Kind,
    hand: Hand,
) -> bool {
    let Some(spec) = kind.tank() else {
        return false;
    };
    let Some(held) = player.get_item_in_hand(hand) else {
        return false;
    };
    let name = fuel::normalize(&held.get_registry_key().await);
    if !spec.is_fill_item(&name) {
        return false;
    }
    let have = held.get_count().await;
    let leftover = kind.leftover(&name);
    let creative = player.get_gamemode() == GameMode::Creative;
    let key = Key::new(world, pos);
    if !dynamo_live(&key) {
        return false;
    }
    ensure_tank_once(&key, pos, kind);
    let at = epos(pos);
    let Ok(sim) = fluid::insert_at(&key.world, at, spec.fluid, tanks::BUCKET_MB, true) else {
        return false;
    };
    if !tanks::is_full_bucket(sim) {
        return false;
    }
    // Reserve the container before the real insert so a break during later awaits
    // cannot leave 1000 mB in the tank and the filled bucket in hand.
    if !creative {
        if have <= 1 {
            match leftover {
                Some(item) => {
                    player
                        .set_item_in_hand(hand, Some(ItemStack::new(item, 1)))
                        .await;
                }
                None => player.set_item_in_hand(hand, None).await,
            }
        } else {
            held.set_count(have - 1).await;
            player.set_item_in_hand(hand, Some(held)).await;
        }
        if !dynamo_live(&key) {
            restore_fill_in_hand(player, hand, &name, have, leftover).await;
            return false;
        }
    }
    let got = fluid::insert_at(&key.world, at, spec.fluid, tanks::BUCKET_MB, false).unwrap_or(0);
    if !tanks::is_full_bucket(got) {
        if got > 0 {
            rollback_extract(&key.world, at, spec.fluid, got);
        }
        if !creative {
            restore_fill_in_hand(player, hand, &name, have, leftover).await;
        }
        return false;
    }
    if !dynamo_live(&key) {
        rollback_extract(&key.world, at, spec.fluid, tanks::BUCKET_MB);
        if !creative {
            restore_fill_in_hand(player, hand, &name, have, leftover).await;
        }
        return false;
    }
    invalidate_tank(&key);
    if !creative
        && have > 1
        && let Some(item) = leftover
    {
        give_or_drop_at_player(player, ItemStack::new(item, 1)).await;
    }
    true
}

fn persist(world: &World, pos: BlockPos, kind: Kind, key: &Key) {
    restore_saved(world, pos, key);
    let stored = energy::get_at(&energy::world_id(world), epos(pos)).map_or(0, |b| b.stored);
    let saved = STATE.with(|s| s.borrow().dynamos.get(key).map(|d| to_saved(d, stored)));
    let Some(saved) = saved else { return };
    STATE.with(|s| {
        if let Some(d) = s.borrow_mut().dynamos.get_mut(key) {
            d.saved = Some(saved.clone());
            d.since_save = 0;
        }
    });
    let bytes = crate::nbt::write_be(kind.key(), &fuel::save_json(&saved));
    let _ = world.set_block_entity_nbt(pos, &bytes);
}

async fn to_item_stack(fuel: &FuelStack) -> ItemStack {
    let stack = ItemStack::new(&fuel.item, fuel.count);
    for (id, level) in &fuel.enchants {
        if let Some(enc) = enchant_from_id(id) {
            stack.add_enchantment(enc, *level).await;
        }
    }
    stack
}

async fn from_item_stack(item: &ItemStack) -> FuelStack {
    let name = fuel::normalize(&item.get_registry_key().await);
    let count = item.get_count().await;
    let mut enchants = Vec::new();
    for ev in item.get_enchantments().await {
        enchants.push((enchant_id(ev.enchantment), ev.level));
    }
    if enchants.is_empty()
        && let Ok(Some(tree)) = item.to_nbt().await
    {
        enchants = enchants_from_nbt(&tree);
    }
    FuelStack {
        item: name,
        count,
        enchants,
    }
}

fn enchant_id(e: Enchantment) -> String {
    let name = match e {
        Enchantment::AquaAffinity => "aqua_affinity",
        Enchantment::BaneOfArthropods => "bane_of_arthropods",
        Enchantment::BindingCurse => "binding_curse",
        Enchantment::BlastProtection => "blast_protection",
        Enchantment::Breach => "breach",
        Enchantment::Channeling => "channeling",
        Enchantment::Density => "density",
        Enchantment::DepthStrider => "depth_strider",
        Enchantment::Efficiency => "efficiency",
        Enchantment::FeatherFalling => "feather_falling",
        Enchantment::FireAspect => "fire_aspect",
        Enchantment::FireProtection => "fire_protection",
        Enchantment::Flame => "flame",
        Enchantment::Fortune => "fortune",
        Enchantment::FrostWalker => "frost_walker",
        Enchantment::Impaling => "impaling",
        Enchantment::Infinity => "infinity",
        Enchantment::Knockback => "knockback",
        Enchantment::Looting => "looting",
        Enchantment::Loyalty => "loyalty",
        Enchantment::LuckOfTheSea => "luck_of_the_sea",
        Enchantment::Lunge => "lunge",
        Enchantment::Lure => "lure",
        Enchantment::Mending => "mending",
        Enchantment::Multishot => "multishot",
        Enchantment::Piercing => "piercing",
        Enchantment::Power => "power",
        Enchantment::ProjectileProtection => "projectile_protection",
        Enchantment::Protection => "protection",
        Enchantment::Punch => "punch",
        Enchantment::QuickCharge => "quick_charge",
        Enchantment::Respiration => "respiration",
        Enchantment::Riptide => "riptide",
        Enchantment::Sharpness => "sharpness",
        Enchantment::SilkTouch => "silk_touch",
        Enchantment::Smite => "smite",
        Enchantment::SoulSpeed => "soul_speed",
        Enchantment::SweepingEdge => "sweeping_edge",
        Enchantment::SwiftSneak => "swift_sneak",
        Enchantment::Thorns => "thorns",
        Enchantment::Unbreaking => "unbreaking",
        Enchantment::VanishingCurse => "vanishing_curse",
        Enchantment::WindBurst => "wind_burst",
    };
    format!("minecraft:{name}")
}

fn enchant_from_id(id: &str) -> Option<Enchantment> {
    let id = id.strip_prefix("minecraft:").unwrap_or(id);
    Some(match id {
        "aqua_affinity" => Enchantment::AquaAffinity,
        "bane_of_arthropods" => Enchantment::BaneOfArthropods,
        "binding_curse" => Enchantment::BindingCurse,
        "blast_protection" => Enchantment::BlastProtection,
        "breach" => Enchantment::Breach,
        "channeling" => Enchantment::Channeling,
        "density" => Enchantment::Density,
        "depth_strider" => Enchantment::DepthStrider,
        "efficiency" => Enchantment::Efficiency,
        "feather_falling" => Enchantment::FeatherFalling,
        "fire_aspect" => Enchantment::FireAspect,
        "fire_protection" => Enchantment::FireProtection,
        "flame" => Enchantment::Flame,
        "fortune" => Enchantment::Fortune,
        "frost_walker" => Enchantment::FrostWalker,
        "impaling" => Enchantment::Impaling,
        "infinity" => Enchantment::Infinity,
        "knockback" => Enchantment::Knockback,
        "looting" => Enchantment::Looting,
        "loyalty" => Enchantment::Loyalty,
        "luck_of_the_sea" => Enchantment::LuckOfTheSea,
        "lunge" => Enchantment::Lunge,
        "lure" => Enchantment::Lure,
        "mending" => Enchantment::Mending,
        "multishot" => Enchantment::Multishot,
        "piercing" => Enchantment::Piercing,
        "power" => Enchantment::Power,
        "projectile_protection" => Enchantment::ProjectileProtection,
        "protection" => Enchantment::Protection,
        "punch" => Enchantment::Punch,
        "quick_charge" => Enchantment::QuickCharge,
        "respiration" => Enchantment::Respiration,
        "riptide" => Enchantment::Riptide,
        "sharpness" => Enchantment::Sharpness,
        "silk_touch" => Enchantment::SilkTouch,
        "smite" => Enchantment::Smite,
        "soul_speed" => Enchantment::SoulSpeed,
        "sweeping_edge" => Enchantment::SweepingEdge,
        "swift_sneak" => Enchantment::SwiftSneak,
        "thorns" => Enchantment::Thorns,
        "unbreaking" => Enchantment::Unbreaking,
        "vanishing_curse" => Enchantment::VanishingCurse,
        "wind_burst" => Enchantment::WindBurst,
        _ => return None,
    })
}

fn nbt_at(tree: &NbtTree, i: u32) -> Option<&NbtTag> {
    tree.tags.get(i as usize)
}

fn compound_child<'a>(tree: &'a NbtTree, tag: &'a NbtTag, key: &str) -> Option<&'a NbtTag> {
    let NbtTag::Compound(entries) = tag else {
        return None;
    };
    let e = entries.iter().find(|e| e.key == key)?;
    nbt_at(tree, e.value)
}

fn nbt_level(tag: &NbtTag) -> Option<u32> {
    match tag {
        NbtTag::Byte(v) => u32::try_from(*v).ok(),
        NbtTag::Short(v) => u32::try_from(*v).ok(),
        NbtTag::Int(v) => u32::try_from(*v).ok(),
        NbtTag::Long(v) => u32::try_from(*v).ok(),
        _ => None,
    }
}

fn collect_enchant_map(tree: &NbtTree, entries: &[NbtEntry]) -> Vec<(String, u32)> {
    let mut out = Vec::new();
    for e in entries {
        if e.key == "levels"
            && let Some(NbtTag::Compound(inner)) = nbt_at(tree, e.value)
        {
            out.extend(collect_enchant_map(tree, inner));
            continue;
        }
        if e.key == "show_in_tooltip" {
            continue;
        }
        if let Some(tag) = nbt_at(tree, e.value)
            && let Some(lvl) = nbt_level(tag)
            && lvl > 0
        {
            out.push((fuel::normalize(&e.key), lvl));
        }
    }
    out
}

fn collect_enchant_list(tree: &NbtTree, ids: &[u32]) -> Vec<(String, u32)> {
    let mut out = Vec::new();
    for &idx in ids {
        let Some(NbtTag::Compound(entries)) = nbt_at(tree, idx) else {
            continue;
        };
        let mut id = None;
        let mut lvl = None;
        for e in entries {
            let Some(tag) = nbt_at(tree, e.value) else {
                continue;
            };
            match e.key.as_str() {
                "id" => {
                    if let NbtTag::StringTag(s) = tag {
                        id = Some(fuel::normalize(s));
                    }
                }
                "lvl" | "level" => lvl = nbt_level(tag),
                _ => {}
            }
        }
        if let (Some(id), Some(lvl)) = (id, lvl)
            && lvl > 0
        {
            out.push((id, lvl));
        }
    }
    out
}

fn enchants_from_nbt(tree: &NbtTree) -> Vec<(String, u32)> {
    let Some(root) = nbt_at(tree, tree.root) else {
        return Vec::new();
    };
    let Some(components) = compound_child(tree, root, "components") else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for key in ["minecraft:enchantments", "minecraft:stored_enchantments"] {
        match compound_child(tree, components, key) {
            Some(NbtTag::Compound(entries)) => out.extend(collect_enchant_map(tree, entries)),
            Some(NbtTag::ListTag(ids)) => out.extend(collect_enchant_list(tree, ids)),
            _ => {}
        }
    }
    out
}

pumpkin_plugin_api::register_plugin!(DynamicsPlugin);
