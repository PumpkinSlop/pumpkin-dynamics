//! Host wiring (wasm only).

use std::cell::RefCell;
use std::collections::HashMap;

use pumpkin_modkit::energy::{self, Buffer};
use pumpkin_plugin_api::events::{
    BlockBreakEvent, BlockPlaceEvent, EventHandler, EventRef, PlayerInteractEvent, PlayerJoinEvent,
    PluginBlockEntityTickEvent,
};
use pumpkin_plugin_api::host::block_content::{
    self, BlockDefinition, BlockDrops, BlockProperty, BlockShape, PropertyKind, PropertyValue,
};
use pumpkin_plugin_api::host::block_placement::{self, PlacementRule, PlacementSource};
use pumpkin_plugin_api::host::event::EventPriority;
use pumpkin_plugin_api::host::item_content::{self, ItemDefinition};
use pumpkin_plugin_api::player::Player;
use pumpkin_plugin_api::plugin_block_entity;
use pumpkin_plugin_api::resource_pack;
use pumpkin_plugin_api::world::{BlockFlags, BlockPos, World};
use pumpkin_plugin_api::{
    Context, Ingredient, ItemStack, Plugin, PluginMetadata, Result, Server, ShapedRecipeBuilder,
    TextComponent, events_wit::InteractAction, permissions,
};

use crate::content::{self, DYNAMO};
use crate::fuel;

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
    /// Fuel energy waiting to burn (PF).
    pending: i64,
    /// Saved data was read back (or the block is new).
    restored: bool,
    /// Ticks since the last save, and the values last saved.
    since_save: u32,
    saved: (i64, i64),
}

#[derive(Default)]
struct State {
    base: u32,
    count: u32,
    dynamos: HashMap<Key, Dynamo>,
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
            description: "Pumpkin Dynamics: Stirling Dynamo power generator.".into(),
            dependencies: vec![],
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
        context.register_event_handler::<PluginBlockEntityTickEvent, _>(
            OnTick,
            EventPriority::Normal,
            false,
        );
        context.register_event_handler::<PlayerJoinEvent, _>(OnJoin, EventPriority::Normal, false);
        let (base, count) = STATE.with(|s| (s.borrow().base, s.borrow().count));
        tracing::info!(base, count, recipes, "pumpkin_dynamics loaded");
        Ok(())
    }

    async fn on_unload(&self, _context: Context) -> Result<()> {
        Ok(())
    }
}

fn definition() -> BlockDefinition {
    BlockDefinition {
        key: DYNAMO.into(),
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
        can_occlude: true,
        replaceable: false,
        map_color: 0,
        collision_shape: BlockShape::FullCube,
        selection_shape: BlockShape::FullCube,
        shape_parts: vec![],
        connect_rules: vec![],
        drops: BlockDrops::SelfItem,
        tags: vec!["minecraft:mineable/pickaxe".into()],
    }
}

fn register_content() -> Result<()> {
    block_content::register_block(&definition()).map_err(|e| format!("block: {e}"))?;
    block_placement::set_block_placement_rules(
        DYNAMO,
        &[PlacementRule {
            property: "facing".into(),
            source: PlacementSource::HorizontalFacing,
            opposite: true,
        }],
    )
    .map_err(|e| format!("placement: {e}"))?;
    plugin_block_entity::register_type(DYNAMO, true).map_err(|e| format!("be: {e}"))?;
    item_content::register_item(&ItemDefinition {
        key: DYNAMO.into(),
        components: vec![],
        max_stack_size: None,
    })
    .map_err(|e| format!("item: {e}"))?;
    block_content::set_block_item(DYNAMO, DYNAMO).map_err(|e| format!("block item: {e}"))?;
    for name in content::ITEMS {
        item_content::register_item(&ItemDefinition {
            key: (*name).into(),
            components: vec![],
            max_stack_size: None,
        })
        .map_err(|e| format!("item {name}: {e}"))?;
    }
    let entry = block_content::get_registered_blocks()
        .into_iter()
        .find(|e| e.key == DYNAMO)
        .ok_or("dynamo missing after registration")?;
    STATE.with(|s| {
        let mut st = s.borrow_mut();
        st.base = entry.base_state_id;
        st.count = entry.state_count;
    });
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

/// `(active, facing)` at `pos`, if it is a dynamo.
fn dynamo_state(world: &World, pos: BlockPos) -> Option<(bool, usize)> {
    let id = world.get_block_state_id(pos) as u32;
    let (base, count) = STATE.with(|s| (s.borrow().base, s.borrow().count));
    (count > 0 && id >= base && id < base + count).then(|| content::decode_index(id - base))
}

fn ensure_buffer(world: World, pos: BlockPos) {
    let _ = energy::create(
        world,
        pos,
        Buffer::new(fuel::BUFFER, fuel::GEN_PER_TICK, fuel::MAX_PUSH),
    );
}

fn track(world: &World, pos: BlockPos) {
    let key = Key::new(world, pos);
    STATE.with(|s| {
        s.borrow_mut().dynamos.entry(key).or_default();
    });
}

struct OnPlace;
impl EventHandler<BlockPlaceEvent> for OnPlace {
    async fn handle(&self, _server: Server, event: EventRef<'_, BlockPlaceEvent>) {
        let Ok(ev) = event.get() else { return };
        if ev.block_placed != DYNAMO || ev.cancelled {
            return;
        }
        let _ = ev
            .target_world
            .set_plugin_block_entity(ev.block_pos, DYNAMO);
        track(&ev.target_world, ev.block_pos);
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
        let known = STATE.with(|s| s.borrow_mut().dynamos.remove(&key).is_some());
        if known || dynamo_state(&ev.target_world, ev.block_pos).is_some() {
            energy::remove(ev.target_world, ev.block_pos);
        }
    }
}

struct OnInteract;
impl EventHandler<PlayerInteractEvent> for OnInteract {
    async fn handle(&self, _server: Server, event: EventRef<'_, PlayerInteractEvent>) {
        let Ok(ev) = event.get() else { return };
        if ev.action != InteractAction::RightClickBlock || ev.player.is_sneaking() {
            return;
        }
        let Some(pos) = ev.clicked_pos else { return };
        if dynamo_state(&ev.target_world, pos).is_none() {
            return;
        }
        let _ = event.update(|e| e.cancelled = true);
        let _ = ev.target_world.set_plugin_block_entity(pos, DYNAMO);
        track(&ev.target_world, pos);
        let key = Key::new(&ev.target_world, pos);
        let inv = ev.player.get_inventory();
        if let Some(item) = inv.get_main_hand() {
            let id = item.get_registry_key().await;
            if let Some(value) = fuel::fuel_value(&id) {
                let count = i64::from(item.get_count().await);
                let pending = STATE.with(|s| s.borrow().dynamos.get(&key).map_or(0, |d| d.pending));
                let take = fuel::items_accepted(pending, value, count);
                if take > 0 {
                    STATE.with(|s| {
                        if let Some(d) = s.borrow_mut().dynamos.get_mut(&key) {
                            d.pending += take * value;
                        }
                    });
                    if take >= count {
                        inv.set_main_hand(None).await;
                    } else {
                        item.set_count((count - take) as u8).await;
                        inv.set_main_hand(Some(item)).await;
                    }
                }
            }
        }
        status(&ev.player, ev.target_world, pos, &key);
    }
}

fn status(player: &Player, world: World, pos: BlockPos, key: &Key) {
    let stored = energy::get(world, pos).map_or(0, |b| b.stored);
    let pending = STATE.with(|s| s.borrow().dynamos.get(key).map_or(0, |d| d.pending));
    let secs = pending / fuel::GEN_PER_TICK / 20;
    let msg = if pending > 0 {
        format!(
            "Stirling Dynamo: {stored}/{} PF, burning {} PF/t ({secs}s of fuel)",
            fuel::BUFFER,
            fuel::GEN_PER_TICK
        )
    } else {
        format!(
            "Stirling Dynamo: {stored}/{} PF, no fuel (right-click with coal, wood...)",
            fuel::BUFFER
        )
    };
    player.send_system_message(TextComponent::text(&msg), true);
}

struct OnTick;
impl EventHandler<PluginBlockEntityTickEvent> for OnTick {
    async fn handle(&self, _server: Server, event: EventRef<'_, PluginBlockEntityTickEvent>) {
        let Ok(ev) = event.get() else { return };
        if ev.type_name != DYNAMO {
            return;
        }
        let pos = ev.position;
        let Some((active, facing)) = dynamo_state(&ev.target_world, pos) else {
            return;
        };
        let key = Key::new(&ev.target_world, pos);
        track(&ev.target_world, pos);
        let world = || event.get().ok().map(|e| e.target_world);
        let buffer = match world().and_then(|w| energy::get(w, pos)) {
            Some(b) => b,
            None => {
                if let Some(w) = world() {
                    ensure_buffer(w, pos);
                }
                Buffer::new(fuel::BUFFER, fuel::GEN_PER_TICK, fuel::MAX_PUSH)
            }
        };
        let needs_restore =
            STATE.with(|s| s.borrow().dynamos.get(&key).is_some_and(|d| !d.restored));
        if needs_restore {
            let saved = ev
                .target_world
                .get_block_entity_nbt(pos)
                .and_then(|b| crate::nbt::read_dyn_data(&b))
                .and_then(|t| fuel::load_json(&t));
            STATE.with(|s| {
                if let Some(d) = s.borrow_mut().dynamos.get_mut(&key) {
                    d.restored = true;
                    if let Some((p, _)) = saved {
                        d.pending = p;
                    }
                }
            });
            if let Some((_, stored)) = saved {
                if stored > 0 {
                    if let Some(w) = world() {
                        ensure_buffer(w, pos);
                    }
                    if let Some(w) = world() {
                        // set_storage's rates would cap this; refill in max-insert steps.
                        let mut left = stored;
                        while left > 0 {
                            let n = world().map_or(0, |w| energy::give(w, pos, left));
                            if n <= 0 {
                                break;
                            }
                            left -= n;
                        }
                        drop(w);
                    }
                }
            }
        }
        let buffer = world().and_then(|w| energy::get(w, pos)).unwrap_or(buffer);
        let pending = STATE.with(|s| s.borrow().dynamos.get(&key).map_or(0, |d| d.pending));
        let made = fuel::generate(pending, buffer.room());
        let made = if made > 0 {
            world().map_or(0, |w| energy::give(w, pos, made))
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
            pos,
            Some(content::output_offset(facing)),
            fuel::MAX_PUSH,
            is_dynamo,
        );
        let stored_now = world()
            .and_then(|w| energy::get(w, pos))
            .map_or(0, |b| b.stored);
        let pending_now = STATE.with(|s| s.borrow().dynamos.get(&key).map_or(0, |d| d.pending));
        let save = STATE.with(|s| {
            let mut st = s.borrow_mut();
            let Some(d) = st.dynamos.get_mut(&key) else {
                return false;
            };
            d.since_save += 1;
            if d.since_save >= 40 && d.saved != (pending_now, stored_now) {
                d.since_save = 0;
                d.saved = (pending_now, stored_now);
                true
            } else {
                if d.since_save >= 40 {
                    d.since_save = 0;
                }
                false
            }
        });
        if save {
            let bytes = crate::nbt::write_be(DYNAMO, &fuel::save_json(pending_now, stored_now));
            let _ = ev.target_world.set_block_entity_nbt(pos, &bytes);
        }
        let now_active = made > 0 || (pending > 0 && buffer.room() == 0);
        if now_active != active {
            let base = STATE.with(|s| s.borrow().base);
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
