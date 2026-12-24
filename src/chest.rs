//! The alchemical chest's lid.
//!
//! Horizon animates a chest lid only for the vanilla chest block names: a mod
//! chest has no `chest` renderer and no lid ticker, so its lid never moved. The
//! block therefore declares an `open` state of its own
//! (`data/equivalent/horizon/block/alchemical_chest.json`) and its blockstate
//! picks a swung-open model; this module keeps that state in step with who has
//! the menu open.
use super::*;

/// (player -> the chest they opened): closed when their menu closes.
fn views() -> &'static Mutex<BTreeMap<u128, (String, [i32; 3])>> {
    static VIEWS: OnceLock<Mutex<BTreeMap<u128, (String, [i32; 3])>>> = OnceLock::new();
    VIEWS.get_or_init(Default::default)
}

/// (chest -> how many players have it open): the lid stays up while any do.
fn openers() -> &'static Mutex<BTreeMap<(String, [i32; 3]), usize>> {
    static OPENERS: OnceLock<Mutex<BTreeMap<(String, [i32; 3]), usize>>> = OnceLock::new();
    OPENERS.get_or_init(Default::default)
}

/// A player opened `pos`: raise the lid on the first opener.
pub fn opened(h: &mut dyn ServerHost, p: PlayerRef, pos: [i32; 3]) {
    let Some(dim) = p.dimension(h) else {
        return;
    };
    let place = (dim.to_string(), pos);
    let count = match openers().lock() {
        Ok(mut m) => {
            let n = m.entry(place.clone()).or_insert(0);
            *n += 1;
            *n
        }
        Err(_) => return,
    };
    if let Ok(mut m) = views().lock() {
        m.insert(p.uuid(), place);
    }
    if count == 1 {
        h.set_block_property(pos, "open", "true");
    }
}

/// A player's menu closed: lower the lid once nobody has it open.
pub fn closed(h: &mut dyn ServerHost, uuid: u128) {
    let Some(place) = views().lock().ok().and_then(|mut m| m.remove(&uuid)) else {
        return;
    };
    let last = match openers().lock() {
        Ok(mut m) => match m.get_mut(&place) {
            Some(n) => {
                *n = n.saturating_sub(1);
                if *n == 0 {
                    m.remove(&place);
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
        h.set_block_property(place.1, "open", "false");
    }
}
