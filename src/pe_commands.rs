//! Upstream ProjectE's `/projecte` management commands, merged into this mod's
//! `/emc` root: table overrides (`setemc`, `removeemc`, `resetemc`), player EMC
//! and knowledge administration, and read-only bag previews.
//!
//! Every one of them needs operator level 2, except reading your own balance.
use super::*;

const ADMIN: u8 = 2;

pub fn register(e: &mut RegisterCommandsEvent<'_>) {
    for usage in [
        "emc setemc <value:text>",
        "emc setemc <value:text> <target:text>",
        "emc removeemc",
        "emc removeemc <target:text>",
        "emc resetemc",
        "emc resetemc <target:text>",
        "emc get",
        "emc get <player:text>",
        "emc add <player:text> <value:text>",
        "emc remove <player:text> <value:text>",
        "emc set <player:text> <value:text>",
        "emc test <player:text> <value:text>",
        "emc knowledge",
        "emc knowledge clear",
        "emc knowledge clear <player:text>",
        "emc knowledge learn <player:text> <item:text>",
        "emc knowledge unlearn <player:text> <item:text>",
        "emc knowledge test <player:text> <item:text>",
        "emc showbag <color:text>",
        "emc showbag <color:text> <player:text>",
    ] {
        e.commands.push(Command::new(usage));
    }
}

fn text<'a>(e: &'a RunModCommandEvent<'_>, name: &str) -> Option<&'a str> {
    match e.command.argument(name) {
        Some(CommandArgumentValue::String(s)) => Some(s.trim()),
        _ => None,
    }
}

fn sender(e: &RunModCommandEvent<'_>) -> Option<PlayerRef> {
    match e.source {
        CommandSource::Player { player, .. } => Some(*player),
        _ => None,
    }
}

fn named(h: &dyn ServerHost, name: &str) -> Option<PlayerRef> {
    h.players().player_by_name(name.trim())
}

/// The item or `#tag` a table command targets: the argument, else the held item.
fn target(h: &mut dyn ServerHost, e: &RunModCommandEvent<'_>, p: PlayerRef) -> Option<String> {
    if let Some(raw) = text(e, "target") {
        if !raw.is_empty() {
            return Some(raw.to_owned());
        }
    }
    gear::held(h, p).map(|(_, s)| s.item().id(h))
}

/// Set (`Some`), clear to worthless (`Some(0)`) or restore the table value (`None`)
/// for one item id, or for every priced item a `#tag` holds. Returns how many ids
/// changed.
fn apply(h: &mut dyn ServerHost, key: &str, value: Option<i64>) -> usize {
    let Some(raw) = key.strip_prefix('#') else {
        custom_emc::set(h, key, value);
        return 1;
    };
    let id = if raw.contains(':') {
        raw.to_owned()
    } else {
        format!("minecraft:{raw}")
    };
    let ids: Vec<String> = {
        let Ok(name) = Identifier::parse(&id) else {
            return 0;
        };
        let tags = h.tags();
        let Some(tag) = tags.key(&name) else {
            return 0;
        };
        let Some(items) = tags.items(tag) else {
            return 0;
        };
        items
            .into_iter()
            .map(|item| item.id(h))
            .filter(|id| emc_index(id).is_some())
            .collect()
    };
    let count = ids.len();
    for id in &ids {
        custom_emc::update(id, value);
    }
    custom_emc::save_now(h);
    count
}

fn table_command(h: &mut dyn ServerHost, e: &RunModCommandEvent<'_>, p: PlayerRef, sub: &str) -> Flow {
    let value = match sub {
        "setemc" => match text(e, "value").and_then(|t| t.parse::<i64>().ok()) {
            Some(v) => Some(v.clamp(0, MAX)),
            None => {
                tell(h, p, "用法：/emc setemc <EMC 值> [物品 ID 或 #标签]，省略物品时用手持物品");
                return Flow::Cancel;
            }
        },
        "removeemc" => Some(0),
        _ => None,
    };
    let Some(key) = target(h, e, p) else {
        tell(h, p, "没有指定物品，也没有手持物品");
        return Flow::Cancel;
    };
    let n = apply(h, &key, value);
    if n == 0 {
        tell(h, p, format!("没有找到已定价的物品：{key}"));
    } else {
        let verb = match sub {
            "setemc" => "设置",
            "removeemc" => "移除",
            _ => "还原",
        };
        tell(h, p, format!("已{verb} {key} 的 EMC（{n} 项）"));
    }
    Flow::Cancel
}

fn balance_command(h: &mut dyn ServerHost, e: &RunModCommandEvent<'_>, me: PlayerRef, sub: &str, admin: bool) -> Flow {
    let Some(name) = text(e, "player") else {
        tell(h, me, "用法：/emc get <玩家> 或 /emc add|remove|set|test <玩家> <数值>");
        return Flow::Cancel;
    };
    let Some(p) = named(h, name) else {
        tell(h, me, format!("找不到在线玩家：{name}"));
        return Flow::Cancel;
    };
    if !admin && p.uuid() != me.uuid() {
        tell(h, me, "需要管理员权限（等级 2）才能改动其他玩家");
        return Flow::Cancel;
    }
    let label = p.name(h).unwrap_or_else(|| name.to_owned());
    let Ok(mut ledger) = Ledger::load(h, p) else {
        tell(h, me, "无法读取该玩家的 EMC 存档");
        return Flow::Cancel;
    };
    let current = ledger.total;
    if sub == "get" {
        tell(h, me, format!("{label} 当前 EMC：{current}"));
        return Flow::Cancel;
    }
    let Some(raw) = text(e, "value") else {
        tell(h, me, "缺少数值");
        return Flow::Cancel;
    };
    let Some(signed) = raw.replace([',', '_'], "").parse::<i128>().ok() else {
        tell(h, me, format!("数值无法解析：{raw}"));
        return Flow::Cancel;
    };
    // A sign flips add and remove, as upstream lets `/projecte emc add -5` take five.
    let (sub, signed) = match (sub, signed < 0) {
        ("add", true) => ("remove", -signed),
        ("remove", true) => ("add", -signed),
        (other, _) => (other, signed),
    };
    let delta = signed.clamp(0, MAX as i128) as i64;
    match sub {
        "add" => {
            ledger.total = ledger.total.saturating_add(delta).min(MAX);
            if ledger.commit(h, p).is_ok() {
                tell(h, me, format!("已给 {label} 增加 {delta} EMC（现在 {total}）", total = ledger.total));
            }
        }
        "remove" => {
            if current < delta {
                tell(h, me, format!("{label} 只有 {current} EMC，扣不了 {delta}"));
                return Flow::Cancel;
            }
            ledger.total -= delta;
            if ledger.commit(h, p).is_ok() {
                tell(h, me, format!("已从 {label} 扣除 {delta} EMC（现在 {total}）", total = ledger.total));
            }
        }
        "set" => {
            ledger.total = delta;
            if ledger.commit(h, p).is_ok() {
                tell(h, me, format!("已把 {label} 的 EMC 设为 {delta}"));
            }
        }
        "test" => {
            let has = if current >= delta { "至少有" } else { "不足" };
            tell(h, me, format!("{label} {has} {delta} EMC（当前 {current}）"));
        }
        _ => {}
    }
    Flow::Cancel
}

fn knowledge_command(h: &mut dyn ServerHost, e: &RunModCommandEvent<'_>, me: PlayerRef, admin: bool) -> Flow {
    let Some(action) = e.command.literals.get(2).map(String::as_str) else {
        tell(h, me, "用法：/emc knowledge clear|learn|unlearn|test <玩家> [物品]");
        return Flow::Cancel;
    };
    let Some(name) = text(e, "player") else {
        tell(h, me, "缺少玩家名");
        return Flow::Cancel;
    };
    let Some(p) = named(h, name) else {
        tell(h, me, format!("找不到在线玩家：{name}"));
        return Flow::Cancel;
    };
    if !admin && p.uuid() != me.uuid() {
        tell(h, me, "需要管理员权限（等级 2）才能改动其他玩家的知识库");
        return Flow::Cancel;
    }
    let label = p.name(h).unwrap_or_else(|| name.to_owned());
    let Ok(mut ledger) = Ledger::load(h, p) else {
        tell(h, me, "无法读取该玩家的知识库");
        return Flow::Cancel;
    };
    if action == "clear" {
        if ledger.learned.is_empty() {
            tell(h, me, format!("{label} 的知识库已经是空的"));
        } else {
            ledger.learned.clear();
            if ledger.commit(h, p).is_ok() {
                tell(h, me, format!("已清空 {label} 的知识库"));
            }
        }
        return Flow::Cancel;
    }
    let Some(id) = text(e, "item") else {
        tell(h, me, "缺少物品 ID");
        return Flow::Cancel;
    };
    let Some(row) = emc(id) else {
        tell(h, me, format!("{id} 没有 EMC 值"));
        return Flow::Cancel;
    };
    let known = ledger.learned.contains(row.0);
    match action {
        "learn" => {
            if known {
                tell(h, me, format!("{label} 已经会 {id} 了"));
            } else {
                ledger.learned.insert(row.0);
                if ledger.commit(h, p).is_ok() {
                    tell(h, me, format!("已让 {label} 学会 {id}"));
                }
            }
        }
        "unlearn" => {
            if !known {
                tell(h, me, format!("{label} 还没学 {id}"));
            } else {
                ledger.learned.remove(row.0);
                if ledger.commit(h, p).is_ok() {
                    tell(h, me, format!("已让 {label} 忘记 {id}"));
                }
            }
        }
        "test" => tell(h, me, format!("{label} {} {id}", if known { "已经学会" } else { "还没学" })),
        _ => tell(h, me, "用法：/emc knowledge clear|learn|unlearn|test <玩家> [物品]"),
    }
    Flow::Cancel
}

fn showbag_command(h: &mut dyn ServerHost, e: &RunModCommandEvent<'_>, me: PlayerRef, admin: bool) -> Flow {
    let Some(colour) = text(e, "color") else {
        tell(h, me, "用法：/emc showbag <颜色> [玩家]，颜色如 white、red、black");
        return Flow::Cancel;
    };
    let Some(bag) = bags::color_named(colour) else {
        tell(h, me, format!("没有这种颜色的炼金袋：{colour}"));
        return Flow::Cancel;
    };
    let target = match text(e, "player") {
        Some(name) => named(h, name),
        None => Some(me),
    };
    let Some(p) = target else {
        tell(h, me, "找不到该玩家（只支持在线玩家）");
        return Flow::Cancel;
    };
    if !admin && p.uuid() != me.uuid() {
        tell(h, me, "需要管理员权限（等级 2）才能查看其他玩家的炼金袋");
        return Flow::Cancel;
    }
    let label = p.name(h).unwrap_or_default();
    if bags::show(h, me.uuid(), bag, p) {
        tell(h, me, format!("正在查看 {label} 的{colour}炼金袋（只读）"));
    } else {
        tell(h, me, format!("打不开 {label} 的{colour}炼金袋"));
    }
    Flow::Cancel
}

/// Answer one `/emc <sub>` that this module owns; `None` leaves it to the table UI.
pub fn run(h: &mut dyn ServerHost, e: &RunModCommandEvent<'_>) -> Option<Flow> {
    let sub = e.command.literals.get(1).map(String::as_str)?;
    let Some(me) = sender(e) else {
        return Some(Flow::Cancel);
    };
    let admin = me.permission_level(h).unwrap_or(0) >= ADMIN;
    let flow = match sub {
        "setemc" | "removeemc" | "resetemc" => {
            if !admin {
                tell(h, me, "需要管理员权限（等级 2）才能改 EMC 表");
                return Some(Flow::Cancel);
            }
            table_command(h, e, me, sub)
        }
        "get" | "add" | "remove" | "set" | "test" => balance_command(h, e, me, sub, admin),
        "knowledge" => knowledge_command(h, e, me, admin),
        "showbag" => showbag_command(h, e, me, admin),
        _ => return None,
    };
    Some(flow)
}
