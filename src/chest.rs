//! Container feedback: the alchemical chest's lid and the open/close sounds.
//!
//! Horizon animates a lid only for the vanilla chest block names (`ticker` in
//! `block_entity_anim` matches `chest`, `trapped_chest`, `ender_chest` and the
//! copper chests), so a mod chest gets neither a lid ticker nor a chest
//! renderer, and a mod container gets no sound at all: vanilla plays
//! `block.chest.open` from `ChestBlockEntity.startOpen`, which only a chest
//! block entity that the engine knows ever does.
//!
//! So the mod does both itself. The block draws its body alone
//! (`equivalent:block/alchemical_chest_body`) and the lid is drawn in
//! `block_entity_submit`: one box swung about the hinge on the lid's back top
//! edge by how far the container is open. The block's own `open` state (kept in
//! step with who has the menu open, so every client sees it) tells each client's
//! ticker where the lid belongs; each client eases its lid there at vanilla's
//! tenth a tick, and the frame is interpolated with the partial tick. Opening and
//! closing play a vanilla container's sound from the server, once, to the players
//! who can see it.
//!
//! The block-scoped hooks (`block_entity_client_ticks`, `block_entity_submit`,
//! `screen`) are looked up by *block*, so a part attached to a block entity
//! *type* never hears them: the lid part is attached with
//! `block_entity_part_on_block` (see `machines::Lid`). Who has the container open
//! comes from the engine's own container hooks (`player_container_open` /
//! `player_container_close`), which fire whether this mod opened the menu or the
//! engine's block container did.
use super::*;

/// The lid's hinge, in blocks from the block's lower north-west corner: the back
/// top edge of the model's lid box (`[1,10,1]`-`[15,15,15]`, hinge side south).
/// The same point `base_chest_open` turns the lid about.
const HINGE: [f32; 3] = [0.5, 0.625, 0.9375];

/// How far one tick takes the lid, as vanilla's `openness += 0.1`.
const STEP: f32 = 0.1;

/// (player -> the container they opened, its dimension, and whether it is the chest).
fn views() -> &'static Mutex<BTreeMap<u128, (String, [i32; 3], bool)>> {
    static VIEWS: OnceLock<Mutex<BTreeMap<u128, (String, [i32; 3], bool)>>> = OnceLock::new();
    VIEWS.get_or_init(Default::default)
}

/// (container -> how many players have it open): a lid stays up while any do.
fn openers() -> &'static Mutex<BTreeMap<(String, [i32; 3]), usize>> {
    static OPENERS: OnceLock<Mutex<BTreeMap<(String, [i32; 3]), usize>>> = OnceLock::new();
    OPENERS.get_or_init(Default::default)
}

/// Chests whose `open` state would not write: the block entity's own `eq_open`
/// byte carries the lid instead, so the client reads it from the synced tag.
fn nbt_lids() -> &'static Mutex<BTreeSet<(String, [i32; 3])>> {
    static NBT_LIDS: OnceLock<Mutex<BTreeSet<(String, [i32; 3])>>> = OnceLock::new();
    NBT_LIDS.get_or_init(Default::default)
}

/// (chest -> its lid's openness last tick and now): each client's own copy.
fn lids() -> &'static Mutex<BTreeMap<[i32; 3], Lid>> {
    static LIDS: OnceLock<Mutex<BTreeMap<[i32; 3], Lid>>> = OnceLock::new();
    LIDS.get_or_init(Default::default)
}

/// One lid: what the last tick left it at, and what it is at now.
#[derive(Clone, Copy, Default)]
struct Lid {
    previous: f32,
    openness: f32,
}

/// The sound a container plays as `open` opens or closes it: vanilla's chest for
/// the chest, a copper chest's for the machines. `false` when the resources have
/// neither, so the caller tries the barrel's, which every version has.
fn plays(h: &mut dyn ServerHost, dim: &str, pos: [i32; 3], open: bool, chest: bool) -> bool {
    let Some(level) = h.level(dim) else {
        return false;
    };
    let at = [
        f64::from(pos[0]) + 0.5,
        f64::from(pos[1]) + 0.5,
        f64::from(pos[2]) + 0.5,
    ];
    let sound = match (chest, open) {
        (true, true) => "minecraft:block.chest.open",
        (true, false) => "minecraft:block.chest.close",
        (false, true) => "minecraft:block.copper_chest.open",
        (false, false) => "minecraft:block.copper_chest.close",
    };
    level.play_sound(h, sound, at, SoundSource::Blocks, 0.5, 1.0)
}

/// Play the container's open or close sound, falling back to a barrel's.
fn sound(h: &mut dyn ServerHost, dim: &str, pos: [i32; 3], open: bool, chest: bool) {
    if plays(h, dim, pos, open, chest) {
        return;
    }
    let fallback = match open {
        true => "minecraft:block.barrel.open",
        false => "minecraft:block.barrel.close",
    };
    if let Some(level) = h.level(dim) {
        let at = [
            f64::from(pos[0]) + 0.5,
            f64::from(pos[1]) + 0.5,
            f64::from(pos[2]) + 0.5,
        ];
        level.play_sound(h, fallback, at, SoundSource::Blocks, 0.5, 1.0);
    }
}

/// Write how far the chest at `pos` is open: its `open` state, which every
/// client's block reads, or the block entity's `eq_open` byte when the block has
/// no such state to write.
fn mark(h: &mut dyn ServerHost, dim: &str, pos: [i32; 3], open: bool) {
    if h.set_block_property(pos, "open", if open { "true" } else { "false" }) {
        if let Ok(mut m) = nbt_lids().lock() {
            m.remove(&(dim.to_owned(), pos));
        }
        return;
    }
    let Some(level) = h.level(dim) else {
        return;
    };
    let Some(entity) = h.block_entity(level, pos) else {
        return;
    };
    let mut patch = Compound::default();
    patch.insert("eq_open".into(), Tag::Byte(i8::from(open)));
    if entity.merge_data(h, patch).is_ok()
        && let Ok(mut m) = nbt_lids().lock()
    {
        if open {
            m.insert((dim.to_owned(), pos));
        } else {
            m.remove(&(dim.to_owned(), pos));
        }
    }
}

/// How far the lid of the container at `pos` belongs: its `open` state as the
/// block reads it, or the `eq_open` byte that `mark` wrote when there was none.
pub fn is_open(state: Option<&str>, nbt: &Compound) -> bool {
    state == Some("true") || matches!(nbt.get(&"eq_open".into()), Some(Tag::Byte(1)))
}

/// Raise or lower the container at `pos` and play its sound: the chest's lid is
/// this mod's, the machines' only their sound.
fn turn(h: &mut dyn ServerHost, dim: &str, pos: [i32; 3], open: bool, chest: bool) {
    if chest {
        mark(h, dim, pos, open);
    }
    sound(h, dim, pos, open, chest);
}

/// A player opened `pos`: raise the lid and play its sound on the first opener.
/// `chest` says the block is the alchemical chest, whose lid this mod draws.
pub fn opened(h: &mut dyn ServerHost, uuid: u128, dim: &str, pos: [i32; 3], chest: bool) {
    // Both the click that opened the menu and the engine's own container hook
    // hear one open: a player holds one container at a time, so the id is enough.
    let fresh = match views().lock() {
        Ok(mut m) => {
            let same = m.contains_key(&uuid);
            if !same {
                m.insert(uuid, (dim.to_owned(), pos, chest));
            }
            !same
        }
        Err(_) => false,
    };
    if !fresh {
        return;
    }
    let first = match openers().lock() {
        Ok(mut m) => {
            let n = m.entry((dim.to_owned(), pos)).or_insert(0);
            *n += 1;
            *n == 1
        }
        Err(_) => false,
    };
    if first {
        turn(h, dim, pos, true, chest);
    }
}

/// A player's menu closed: lower the lid and play its sound once nobody has it open.
pub fn closed(h: &mut dyn ServerHost, uuid: u128) {
    let Some((dim, pos, chest)) = views().lock().ok().and_then(|mut m| m.remove(&uuid)) else {
        return;
    };
    let last = match openers().lock() {
        Ok(mut m) => match m.get_mut(&(dim.clone(), pos)) {
            Some(n) => {
                *n = n.saturating_sub(1);
                if *n == 0 {
                    m.remove(&(dim.clone(), pos));
                    true
                } else {
                    false
                }
            }
            None => false,
        },
        Err(_) => false,
    };
    if last {
        turn(h, &dim, pos, false, chest);
    }
}

/// Clear a lid a saved world left up: the chest says `open` while no menu holds
/// it (the world was saved with its menu open). Cost is one block read a tick
/// for a chest, and nothing once it is down.
pub fn repair(h: &mut dyn ServerHost, level: LevelRef, dim: &str, pos: [i32; 3]) {
    if openers()
        .lock()
        .ok()
        .is_some_and(|m| m.contains_key(&(dim.to_owned(), pos)))
    {
        return;
    }
    let mut open = nbt_lids()
        .lock()
        .ok()
        .is_some_and(|m| m.contains(&(dim.to_owned(), pos)));
    if !open {
        let Some(state) = level.block_state(h, pos) else {
            return;
        };
        let states = h.block_states();
        open = state.property(&states, "open").ok().flatten() == Some("true");
        if !open {
            return;
        }
    }
    mark(h, dim, pos, false);
}

/// A client tick of the chest at `pos`: ease its lid towards `open`.
pub fn client_tick(pos: [i32; 3], open: bool) {
    let Ok(mut lids) = lids().lock() else {
        return;
    };
    let lid = lids.entry(pos).or_default();
    lid.previous = lid.openness;
    lid.openness = (lid.openness + if open { STEP } else { -STEP }).clamp(0.0, 1.0);
    if !open && lid.openness <= 0.0 && lid.previous <= 0.0 {
        lids.remove(&pos);
    }
}

/// How far the lid at `pos` is open this frame, 0 closed to 1 up.
fn openness(pos: [i32; 3], partial: f32) -> f32 {
    let Ok(lids) = lids().lock() else {
        return 0.0;
    };
    match lids.get(&pos) {
        Some(lid) => lid.previous + (lid.openness - lid.previous) * partial,
        None => 0.0,
    }
}

/// The lid box's faces, by `Direction` order (down, up, north, south, west,
/// east), with the box's own UVs from `base_chest` as a model face writes them.
fn faces() -> [Option<CubeFace<'static>>; 6] {
    const CHEST: &str = "equivalent:block/alchemical_chest";
    [
        Some(CubeFace::new(CHEST).with_uv([3.5, 3.5, 7.0, 0.0])),
        Some(CubeFace::new(CHEST).with_uv([7.0, 3.5, 10.5, 0.0])),
        Some(CubeFace::new(CHEST).with_uv([10.5, 4.65, 14.0, 3.5])),
        Some(CubeFace::new(CHEST).with_uv([3.5, 4.7, 7.0, 3.5])),
        Some(CubeFace::new(CHEST).with_uv([0.0, 4.7, 3.5, 3.5])),
        Some(CubeFace::new(CHEST).with_uv([7.0, 4.7, 10.5, 3.5])),
    ]
}

/// Draw the lid of the chest at the event's position, swung open by its
/// openness, in the block's facing as its blockstate turns the body.
pub fn submit(h: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
    let states = h.block_states();
    // The blockstate turns `facing=east` with `y` 90, which takes north to east
    // (`fusion::turned`): the opposite sign of `Axis.rotationDegrees`.
    let yaw = match event.state.property(&states, "facing").ok().flatten() {
        Some("east") => -90.0,
        Some("south") => -180.0,
        Some("west") => -270.0,
        _ => 0.0,
    };
    let open = openness(event.pos, event.draw.partial());
    // Vanilla's ease out: the lid starts fast and settles, `1 - (1 - f)^3`.
    let lift = 1.0 - (1.0 - open) * (1.0 - open) * (1.0 - open);
    let draw = &mut *event.draw;
    draw.push();
    draw.rotate_about([0.0, 1.0, 0.0], yaw, [0.5, 0.0, 0.5]);
    if lift > 0.0 {
        draw.rotate_about([1.0, 0.0, 0.0], 90.0 * lift, HINGE);
    }
    draw.cube([1.0, 10.0, 1.0], [15.0, 15.0, 15.0], faces(), 0xFF_FFFF);
    draw.pop();
}
