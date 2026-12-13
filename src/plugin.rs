//! Host wiring (wasm only).

use std::cell::RefCell;
use std::collections::HashMap;

use pumpkin_modkit::energy::{self, Buffer};
use pumpkin_modkit::item::Icon;
use pumpkin_plugin_api::events::{
    BlockBreakEvent, BlockPlaceEvent, EventHandler, EventRef, InventoryClickEvent,
    InventoryCloseEvent, PlayerInteractEvent, PlayerJoinEvent, PluginBlockEntityTickEvent,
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
    Context, Ingredient, ItemStack, Plugin, PluginMetadata, Result, Screen, Server,
    ShapedRecipeBuilder, TextComponent, common::ClickType, events_wit::InteractAction, permissions,
};

use crate::content;
use crate::fuel;
use crate::kinds::Kind;

#[derive(Clone, PartialEq, Eq, Hash)]
struct Key {
    world: String,
    x: i32,
    y: i32,
    z: i32,
}

impl Key {
    fn new(world: &World, pos: BlockPos) -> Self {
        Self {
            world: world.get_id(),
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
}

/// Everything the screen shows.
#[derive(Clone, PartialEq, Eq)]
struct View {
    kind: Kind,
    pending: i64,
    burn_total: i64,
    stored: i64,
    slot: fuel::FuelSlot,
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
            description: "Pumpkin Dynamics: Thermal-style dynamos (Stirling plus Magmatic, Compression, Numismatic, Lapidary, Gourmand).".into(),
            dependencies: vec![pumpkin_modkit::energy::PLUGIN_ID.into()],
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
        context.register_event_handler::<BlockBreakEvent, _>(OnBreak, EventPriority::Normal, true);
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

/// modkit's own `BlockPos` (used by the `modkit-energy` client) from the host position.
fn epos(pos: BlockPos) -> pumpkin_modkit::chunk::BlockPos {
    pumpkin_modkit::chunk::BlockPos::new(pos.x, pos.y, pos.z)
}

fn ensure_buffer(world: World, pos: BlockPos) {
    let _ = energy::create(
        world,
        epos(pos),
        Buffer::new(fuel::BUFFER, fuel::GEN_PER_TICK, fuel::MAX_PUSH),
    );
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
        STATE.with(|s| {
            if let Some(d) = s
                .borrow_mut()
                .dynamos
                .get_mut(&Key::new(&ev.target_world, ev.block_pos))
            {
                d.restored = true;
            }
        });
        if let Ok(ev) = event.get() {
            ensure_buffer(ev.target_world, ev.block_pos);
        }
    }
}

struct OnBreak;
impl EventHandler<BlockBreakEvent> for OnBreak {
    async fn handle(&self, _server: Server, event: EventRef<'_, BlockBreakEvent>) {
        let Ok(ev) = event.get() else { return };
        let key = Key::new(&ev.target_world, ev.block_pos);
        let removed = STATE.with(|s| s.borrow_mut().dynamos.remove(&key));
        if removed.is_some() || dynamo_at(&ev.target_world, ev.block_pos).is_some() {
            energy::remove(ev.target_world, epos(ev.block_pos));
        }
        // The fuel in the slot drops with the block.
        if let Some(Dynamo {
            slot: Some((item, count)),
            ..
        }) = removed
            && ev.should_drop
            && let Ok(ev) = event.get()
        {
            let at = (
                f64::from(ev.block_pos.x) + 0.5,
                f64::from(ev.block_pos.y) + 0.5,
                f64::from(ev.block_pos.z) + 0.5,
            );
            let _ = ev
                .target_world
                .drop_item_naturally(at, ItemStack::new(&item, count))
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
        // Sneaking lets the click through, so a block in hand is placed against the dynamo.
        if ev.action != InteractAction::RightClickBlock || ev.player.is_sneaking() {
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
        if should_open(&ev.player, &key) {
            restore_saved(&ev.target_world, pos, &key);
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
    let gui = Gui::new(Screen::Hopper, TextComponent::text(kind.title()));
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
    let stored = energy::get(world, epos(pos)).map_or(0, |b| b.stored);
    STATE.with(|s| {
        s.borrow().dynamos.get(key).map_or(
            View {
                kind,
                pending: 0,
                burn_total: 0,
                stored,
                slot: None,
            },
            |d| View {
                kind: d.kind,
                pending: d.pending,
                burn_total: d.burn_total,
                stored,
                slot: d.slot.clone(),
            },
        )
    })
}

/// Paints the screen: readouts in the outer slots, the fuel stack in the middle.
async fn render(inv: &Inventory, v: &View) {
    let full = v.stored >= fuel::BUFFER;
    let burning = v.pending > 0;
    let generating = if burning && !full {
        fuel::GEN_PER_TICK.min(v.pending)
    } else {
        0
    };
    let (gen_name, gen_state) = if generating > 0 {
        (format!("Generating {generating} PF/t"), "Burning fuel")
    } else if burning {
        (
            "Generating 0 PF/t".to_owned(),
            "Paused: energy buffer is full",
        )
    } else if v.slot.is_some() {
        ("Generating 0 PF/t".to_owned(), "Starting up")
    } else {
        ("Generating 0 PF/t".to_owned(), v.kind.empty_prompt())
    };
    let gen_icon = Icon::new("minecraft:redstone")
        .name(gen_name)
        .lore(gen_state)
        .lore(format!("Burns {} PF/t while fueled", fuel::GEN_PER_TICK));

    let pct = fuel::burn_percent(v.pending, v.burn_total);
    let burn_icon = if burning {
        Icon::new("minecraft:blaze_powder")
            .name(format!("Burn progress {pct}%"))
            .lore(fuel::bar(pct, 100, 20))
            .lore(format!(
                "{}s left on this item",
                v.pending / fuel::GEN_PER_TICK / 20
            ))
    } else {
        Icon::new("minecraft:gunpowder")
            .name("Burn progress: idle")
            .lore(fuel::bar(0, 100, 20))
    };

    let energy_icon = Icon::new("minecraft:redstone_block")
        .name(format!(
            "Stored {} / {} PF",
            fuel::group(v.stored),
            fuel::group(fuel::BUFFER)
        ))
        .lore(fuel::bar(v.stored, fuel::BUFFER, 20))
        .lore(format!("{}% full", v.stored * 100 / fuel::BUFFER));

    let out_icon = Icon::new("minecraft:hopper")
        .name(format!("Pushes up to {} PF/t", fuel::MAX_PUSH))
        .lore("Out of the back, then to any other neighbour")
        .lore(v.kind.fuel_hint());

    inv.set_item(0, Some(gen_icon.to_stack().await)).await;
    inv.set_item(1, Some(burn_icon.to_stack().await)).await;
    match &v.slot {
        Some((item, count)) => {
            inv.set_item(FUEL_SLOT as u32, Some(ItemStack::new(item, *count)))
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
            }
        } else if let Some(item) = non_empty(ev.clicked_item).await {
            shift_in(&ev.player, &key, kind, ev.slot - TOP_SLOTS, item).await;
        }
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
            let Some((item, count)) = slot else { return };
            let left = inv.give_item(ItemStack::new(&item, count), false).await;
            let left = match left {
                Some(rest) => rest.get_count().await,
                None => 0,
            };
            set_slot(key, (left > 0).then_some((item, left)));
        }
        ClickType::Left | ClickType::Right => match cursor {
            None => {
                let Some((_, count)) = slot else { return };
                let take = if right { count.div_ceil(2) } else { count };
                let taken = STATE.with(|s| {
                    s.borrow_mut()
                        .dynamos
                        .get_mut(key)
                        .and_then(|d| fuel::slot_take(&mut d.slot, take))
                });
                if let Some((item, n)) = taken {
                    inv.set_cursor_item(Some(ItemStack::new(&item, n))).await;
                }
            }
            Some(held) => {
                let name = fuel::normalize(&held.get_registry_key().await);
                if kind.fuel_value(&name).is_none() {
                    return;
                }
                let have = held.get_count().await;
                let amount = if right { 1 } else { have };
                let put = STATE.with(|s| {
                    s.borrow_mut().dynamos.get_mut(key).map_or(0, |d| {
                        fuel::slot_insert_if(&mut d.slot, &name, amount, |i| {
                            kind.fuel_value(i).is_some()
                        })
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
                    && let Some((old, old_count)) = slot
                    && old != name
                    && have <= fuel::stack_limit(&name)
                {
                    // A different fuel: swap it with the cursor.
                    set_slot(key, Some((name, have)));
                    inv.set_cursor_item(Some(ItemStack::new(&old, old_count)))
                        .await;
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
    let name = fuel::normalize(&item.get_registry_key().await);
    let have = item.get_count().await;
    let put = STATE.with(|s| {
        s.borrow_mut().dynamos.get_mut(key).map_or(0, |d| {
            fuel::slot_insert_if(&mut d.slot, &name, have, |i| kind.fuel_value(i).is_some())
        })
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

struct OnTick;
impl EventHandler<PluginBlockEntityTickEvent> for OnTick {
    async fn handle(&self, _server: Server, event: EventRef<'_, PluginBlockEntityTickEvent>) {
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
        let world = || event.get().ok().map(|e| e.target_world);
        let buffer = match world().and_then(|w| energy::get(w, epos(pos))) {
            Some(b) => b,
            None => {
                if let Some(w) = world() {
                    ensure_buffer(w, pos);
                }
                Buffer::new(fuel::BUFFER, fuel::GEN_PER_TICK, fuel::MAX_PUSH)
            }
        };
        restore_saved(&ev.target_world, pos, &key);
        let to_give = STATE.with(|s| {
            s.borrow_mut()
                .dynamos
                .get_mut(&key)
                .map_or(0, |d| std::mem::take(&mut d.energy_to_give))
        });
        if to_give > 0 {
            if let Some(w) = world() {
                ensure_buffer(w, pos);
            }
            // set_storage's rates would cap this; refill in max-insert steps.
            let mut left = to_give;
            while left > 0 {
                let n = world().map_or(0, |w| energy::give(w, epos(pos), left));
                if n <= 0 {
                    break;
                }
                left -= n;
            }
        }
        let buffer = world()
            .and_then(|w| energy::get(w, epos(pos)))
            .unwrap_or(buffer);
        // Start the next fuel item once the current one is spent and the buffer has room.
        let leftover = STATE.with(|s| {
            s.borrow_mut().dynamos.get_mut(&key).and_then(|d| {
                fuel::refuel_full(
                    &mut d.pending,
                    &mut d.burn_total,
                    &mut d.slot,
                    buffer.room(),
                    |item| kind.fuel_value(item),
                    |item| kind.leftover(item).map(str::to_owned),
                )
                .drop
            })
        });
        if let Some(item) = leftover {
            let at = (
                f64::from(pos.x) + 0.5,
                f64::from(pos.y) + 0.5,
                f64::from(pos.z) + 0.5,
            );
            let _ = ev
                .target_world
                .drop_item_naturally(at, ItemStack::new(&item, 1))
                .await;
        }
        let pending = STATE.with(|s| s.borrow().dynamos.get(&key).map_or(0, |d| d.pending));
        let made = fuel::generate(pending, buffer.room());
        let made = if made > 0 {
            world().map_or(0, |w| energy::give(w, epos(pos), made))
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
        let is_dynamo = |p: BlockPos| {
            let k = Key {
                world: key.world.clone(),
                x: p.x,
                y: p.y,
                z: p.z,
            };
            STATE.with(|s| s.borrow().dynamos.contains_key(&k))
        };
        energy::push_to_neighbours(
            world,
            epos(pos),
            Some(content::output_offset(facing)),
            fuel::MAX_PUSH,
            |p| {
                is_dynamo(BlockPos {
                    x: p.x,
                    y: p.y,
                    z: p.z,
                })
            },
        );
        let stored_now = world()
            .and_then(|w| energy::get(w, epos(pos)))
            .map_or(0, |b| b.stored);
        let view = STATE.with(|s| {
            s.borrow().dynamos.get(&key).map(|d| View {
                kind: d.kind,
                pending: d.pending,
                burn_total: d.burn_total,
                stored: stored_now,
                slot: d.slot.clone(),
            })
        });
        let Some(view) = view else { return };
        let to_save = fuel::Saved {
            pending: view.pending,
            stored: view.stored,
            burn_total: view.burn_total,
            fuel: view.slot.clone(),
        };
        let save = STATE.with(|s| {
            let mut st = s.borrow_mut();
            let Some(d) = st.dynamos.get_mut(&key) else {
                return false;
            };
            d.since_save += 1;
            if d.since_save >= 40 {
                d.since_save = 0;
                if d.saved.as_ref() != Some(&to_save) {
                    d.saved = Some(to_save.clone());
                    return true;
                }
            }
            false
        });
        if save {
            let bytes = crate::nbt::write_be(kind.key(), &fuel::save_json(&to_save));
            let _ = ev.target_world.set_block_entity_nbt(pos, &bytes);
        }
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
        let pending = view.pending;
        let now_active = made > 0 || (pending > 0 && buffer.room() == 0);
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

pumpkin_plugin_api::register_plugin!(DynamicsPlugin);
