//! `/emc setemc`, `removeemc` and `resetemc` overrides, by item id, kept in the
//! world's data folder so they survive a restart.
//!
//! [`crate::emc`] answers through these first, so a custom value reaches every
//! trade, tooltip, machine and ledger lookup at once. `None` clears the
//! override (the table value again); `Some(0)` prices the item as worthless.
use super::*;

const FILE: &str = "custom_emc.json";

fn store() -> &'static Mutex<BTreeMap<String, i64>> {
    static STORE: OnceLock<Mutex<BTreeMap<String, i64>>> = OnceLock::new();
    STORE.get_or_init(Default::default)
}

fn interned() -> &'static Mutex<BTreeMap<String, &'static str>> {
    static NAMES: OnceLock<Mutex<BTreeMap<String, &'static str>>> = OnceLock::new();
    NAMES.get_or_init(Default::default)
}

/// The override for `id`, if any.
pub fn value(id: &str) -> Option<i64> {
    store().lock().ok().and_then(|m| m.get(id).copied())
}

/// A `'static` copy of `id`, so an item the shipped table never priced can carry
/// a ledger row. Interned once per id, never per lookup.
pub fn intern(id: &str) -> Option<&'static str> {
    let mut names = interned().lock().ok()?;
    if let Some(text) = names.get(id) {
        return Some(*text);
    }
    let text: &'static str = Box::leak(id.to_owned().into_boxed_str());
    names.insert(id.to_owned(), text);
    Some(text)
}

/// Set (`Some`) or clear (`None`) an override in memory.
pub fn update(id: &str, value: Option<i64>) {
    if let Ok(mut m) = store().lock() {
        match value {
            Some(v) => {
                m.insert(id.to_owned(), v.clamp(0, MAX));
            }
            None => {
                m.remove(id);
            }
        }
    }
}

pub fn save_now(h: &mut dyn ServerHost) {
    let Ok(path) = ConfigPath::new(FILE) else {
        return;
    };
    let body = store()
        .lock()
        .map(|m| m.iter().map(|(id, v)| format!("{id}={v}")).collect::<Vec<_>>().join("\n"))
        .unwrap_or_default();
    let _ = h.world_data_files().write(&path, body.as_bytes());
}

/// Set or clear one override and persist the whole map.
pub fn set(h: &mut dyn ServerHost, id: &str, value: Option<i64>) {
    update(id, value);
    save_now(h);
}

/// The per-world overrides, read once when the world loads.
pub fn load(h: &mut dyn ServerHost) {
    let Ok(path) = ConfigPath::new(FILE) else {
        return;
    };
    let Ok(bytes) = h.world_data_files().read(&path) else {
        return;
    };
    let Ok(text) = String::from_utf8(bytes) else {
        return;
    };
    let Ok(mut m) = store().lock() else {
        return;
    };
    m.clear();
    for line in text.lines() {
        let Some((id, raw)) = line.trim().split_once('=') else {
            continue;
        };
        if let Ok(v) = raw.trim().parse::<i64>() {
            m.insert(id.trim().to_owned(), v.clamp(0, MAX));
        }
    }
}

fn stamp() -> &'static Mutex<Option<i64>> {
    static STAMP: OnceLock<Mutex<Option<i64>>> = OnceLock::new();
    STAMP.get_or_init(Default::default)
}

/// Read the overrides once per world: on the first tick, and again when a
/// different world starts its game clock over.
pub fn ensure_loaded(h: &mut dyn ServerHost) {
    let now = h
        .level(h.dimension())
        .and_then(|l| l.game_time(h))
        .unwrap_or(0);
    let Ok(mut last) = stamp().lock() else {
        return;
    };
    let reload = last.is_none_or(|t| now < t);
    *last = Some(now);
    if reload {
        load(h);
    }
}

