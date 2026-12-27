use mod_api::*;
use std::{collections::{BTreeMap,BTreeSet}, sync::{Mutex,OnceLock,atomic::{AtomicU64,Ordering}}};

mod table;
mod own_emc;
mod cross_emc;
mod transmute_data;
mod transmute;
mod chest;
mod custom_emc;
mod pe_commands;
mod gui;
mod gear;
mod armor_parity;
mod tool_actions;
mod machines;
mod accessories;
mod bolts;
mod configure;
mod bags;
mod powers;
mod pedestal;
mod crafting;
mod nova;
mod workbench;
use table::EMC;
use own_emc::MOD_EMC;
use cross_emc::CROSS_EMC;
const TABLE: &str = "equivalent:transmutation_table";
const TABLET: &str = "equivalent:transmutation_tablet";
const SAVE: &str = "equivalent:ledger_v1";
const ROWS: u8 = 5;
const SIZE: usize = 9 * ROWS as usize;
const PREVIOUS: i32 = 36;
const NEXT_PAGE: i32 = 37;
const CLEAR_SEARCH: i32 = 38;
const UI_HEADER: usize = 39;
const PAGE: usize = 16;
const UI_MARK: &str = "等价交换 | ";
const PICKED: usize = 40;
const FOCUS: usize = 42;
const RING: usize = 20;
const MAX: i64 = 9_000_000_000_000_000;
type Row = (&'static str, &'static str, i64);

fn emc_index(id:&str)->Option<usize>{
    if id.starts_with("equivalent:") {
        MOD_EMC.binary_search_by(|row|row.0.cmp(id)).ok().map(|i|EMC.len()+i)
    }else if id.starts_with("avaritia:") {
        CROSS_EMC.binary_search_by(|row|row.0.cmp(id)).ok().map(|i|EMC.len()+MOD_EMC.len()+i)
    }else{EMC.binary_search_by(|row|row.0.cmp(id)).ok()}
}
fn emc_at(index:usize)->Option<Row>{
    if index<EMC.len(){EMC.get(index).copied()}
    else if index<EMC.len()+MOD_EMC.len(){MOD_EMC.get(index-EMC.len()).copied()}
    else{CROSS_EMC.get(index-EMC.len()-MOD_EMC.len()).copied()}
}
fn emc(id:&str)->Option<Row>{
    let base=emc_index(id).and_then(emc_at);
    let Some(custom)=custom_emc::value(id) else{return base};
    // A custom value overrides the table for this id, including one the table never priced.
    if custom<=0 {return None}
    match base {
        Some((key,name,_))=>Some((key,name,custom)),
        None=>custom_emc::intern(id).map(|key|(key,key,custom))
    }
}
fn string(s: &str) -> Tag { Tag::String(s.into()) }
fn cmp(data: &Compound, key: &str) -> Option<Compound> {
    match data.get(&key.into()) { Some(Tag::Compound(v)) => Some(v.clone()), _ => None }
}
#[derive(Default)]
struct Ledger {
    root: Compound,
    total: i64,
    learned: BTreeSet<&'static str>,
    filter: String,
}
impl Ledger {
    fn decode(root: Compound) -> Self {
        let save = cmp(&root, "PlayerPersisted").and_then(|p|cmp(&p,SAVE)).unwrap_or_default();
        let total = match save.get(&"balance".into()) { Some(Tag::Long(n)) => (*n).clamp(0,MAX), _ => 0 };
        let filter = match save.get(&"filter".into()) {
            Some(Tag::String(s)) => s.to_string_lossy().chars().filter(|c|*c!='|').take(48).collect(), _ => String::new()
        };
        let mut learned=BTreeSet::new();
        if let Some(Tag::List(ids))=save.get(&"learned".into()) {
            for entry in ids.iter().take(EMC.len()+MOD_EMC.len()+CROSS_EMC.len()) {
                if let Tag::String(id)=entry && let Some(row)=emc(&id.to_string_lossy()) {learned.insert(row.0);}
            }
        }
        Self {root,total,learned,filter}
    }
    fn load(h: &dyn ServerHost,p: PlayerRef) -> Result<Self,&'static str> {
        Ok(Self::decode(p.persistent_data(h).ok_or("无法读取 EMC 存档")?))
    }
    fn encode(&mut self) -> Compound {
        let mut persisted = cmp(&self.root,"PlayerPersisted").unwrap_or_default();
        let mut save = cmp(&persisted,SAVE).unwrap_or_default();
        save.insert("balance".into(), Tag::Long(self.total));
        save.insert("filter".into(), string(&self.filter));
        save.insert("learned".into(),Tag::List(self.learned.iter().map(|id|string(id)).collect()));
        persisted.insert(SAVE.into(),Tag::Compound(save));
        self.root.insert("PlayerPersisted".into(),Tag::Compound(persisted));
        self.root.clone()
    }
    fn commit(&mut self,h: &mut dyn ServerHost,p:PlayerRef) -> Result<(),&'static str> {
        p.set_persistent_data(h,self.encode()).map_err(|_|"EMC 存档写入失败，未成交")
    }
    fn visible(&self, available:i64) -> Vec<Row> {
        let f=self.filter.as_str();
        let mut rows=self.learned.iter().filter_map(|id|emc(id))
            .filter(|r|r.2<=available && f.split_whitespace().all(|q|r.0.contains(q)||r.1.contains(q)))
            .collect::<Vec<_>>();
        rows.sort_unstable_by_key(|r|{
            let exact=!f.is_empty() && (r.0==f || r.1==f || r.0.strip_prefix("minecraft:")==Some(f));
            (!exact,std::cmp::Reverse(r.2),r.0)
        });
        rows
    }
}

#[derive(Clone)]
enum Source {
    Block{dimension:String,pos:[i32;3]},
    Tablet{slot:u32},
}
impl Source {
    fn valid(&self,h: &dyn ServerHost,p: PlayerRef) -> bool {
        match self {
            Self::Block{dimension,pos} => {
                if p.dimension(h).is_none_or(|d| d.to_string()!=*dimension) {return false}
                if p.entity().eye_position(h).is_none_or(|x| x.into_iter().zip(pos)
                    .map(|(a,b)| (a-*b as f64-0.5).powi(2)).sum::<f64>()>64.0) {return false}
                p.level(h).and_then(|l|l.block_state(h,*pos)).is_some_and(|s|s.block().id(h)==TABLE)
            }
            Self::Tablet{slot} => p.inventory_slots(h).is_some_and(|slots| slots.iter().any(|(i,s)| i==slot && s.item().id(h)==TABLET)),
        }
    }
}
type Sockets=[Option<(u32,ItemStack)>;8];
fn validate_sockets(h:&dyn Host,sockets:&mut Sockets,inventory:&[(u32,ItemStack)]) {
    let mut seen=BTreeSet::new();
    for socket in sockets {
        if !socket.as_ref().is_some_and(|(slot,stack)|
            seen.insert(*slot) && *slot<36 && stack.count()==1 &&
            gear::star(&stack.item().id(h)) &&
            inventory.iter().any(|(i,s)|i==slot&&s==stack)) { *socket=None; }
    }
}
fn available_emc(h:&dyn Host,total:i64,sockets:&Sockets)->i64 {
    total+sockets.iter().flatten().filter_map(|(_,s)|gear::star_amount(h,s).map(|(value,_)|value)).sum::<i64>()
}
fn change_stars(h:&mut dyn ServerHost,p:PlayerRef,sockets:&mut Sockets,mut left:i64,charge:bool)->Result<i64,&'static str>{
    for (slot,s) in sockets.iter_mut().flatten(){
        if left==0{break}
        let Some((value,cap))=gear::star_amount(h,s)else{continue};
        let amount=left.min(if charge{cap-value}else{value});
        if amount==0{continue}
        let mut new=s.clone();
        if !gear::write_star(&mut new,if charge{value+amount}else{value-amount}){return Err("无法写入克莱因之星，未成交")}
        p.set_inventory_slot(h,*slot,Some(new.clone())).map_err(|_|"无法修改克莱因之星，未成交")?;
        *s=new;
        left-=amount;
    }
    Ok(left)
}
#[derive(Clone)]
struct View {
    source: Source,
    window: i32,
    page: usize,
    last: usize,
    selected: Option<(u32,ItemStack)>,
    sockets: Sockets,
    focus: Option<Row>,
    notice: String,
    items: [Option<Row>; PAGE],
    rev: u32,
    flip_tick: u64,
    buy_tick: u64,
}
pub struct Equivalent { screens: Mutex<BTreeMap<u128,View>>, ui: Mutex<gui::Ui>, gear: Mutex<gear::State>, armor: armor_parity::State, bags: bags::Bags, config: configure::Config, bench: workbench::Bench, clock: AtomicU64 }
impl Default for Equivalent {
    fn default() -> Self { Self { screens: Mutex::new(BTreeMap::new()), ui: Mutex::default(), gear: Mutex::default(), armor: armor_parity::State::default(), bags: bags::Bags::default(), config: configure::Config::default(), bench: workbench::Bench::default(), clock: AtomicU64::new(0) } }
}
impl Equivalent {
    fn now(&self)->u64 { self.clock.load(Ordering::Relaxed) }
}

// Bags and portable workbench still use six rows.
fn inventory_slot(slot:i32)->Option<u32> { player_menu_inventory_slot(slot,54) }
fn player_menu_inventory_slot(slot:i32,size:usize)->Option<u32> {
    match slot - size as i32 {
        i @ 0..=26 => Some(i as u32+9),
        i @ 27..=35 => Some(i as u32-27),
        _ => None,
    }
}
fn preview(s:&ItemStack)->ItemStack {
    let mut stack=s.clone();
    let _=stack.set_count(1);
    stack
}
fn payload_nonempty(t:&Tag)->bool {
    match t {
        Tag::End=>false,
        Tag::List(t)=>!t.is_empty(),
        Tag::Compound(t)=>!t.is_empty(),
        Tag::String(t)=>!t.0.is_empty(),
        _=>true,
    }
}
fn has_cargo(s:&ItemStack)->bool {
    s.components().is_some_and(|x|x.as_nbt().iter().any(|(id,value)|{
        let id=id.to_string_lossy();
        matches!(id.as_ref(),"minecraft:container"|"minecraft:bundle_contents"|"minecraft:charged_projectiles"|
            "minecraft:bees"|"minecraft:block_entity_data"|"minecraft:entity_data"|"minecraft:bucket_entity_data") && payload_nonempty(value)
    }))
}
fn plain(s:&ItemStack) -> bool { !s.is_damaged() && s.components().is_none() }
fn stack(h:&dyn Host,id:&str,count:u32)->Option<ItemStack>{
    ItemStack::new(h.item_key(&Identifier::parse(id).ok()?)?, count)
}
fn decorate(mut icon: ItemStack,name:&str,lore:&str)->ItemStack{
    let mut patch=Compound::default();
    patch.insert("minecraft:item_name".into(),string(name));
    if !lore.is_empty() {
        patch.insert("minecraft:lore".into(),Tag::List(vec![string(lore)]));
    }
    let _=icon.apply_components(&patch);
    icon
}
/// 界面标题无法用 menu_set_items 原地更新，动态标题改由隐藏槽 39 的石头携带。
fn header_icon(h:&dyn Host,balance:i64,page:usize,pages:usize,hidden:&str,filter:&str,notice:&str,rev:u32)->Option<ItemStack>{
    let mut icon=stack(h,"minecraft:stone",1)?;
    let mut d=Compound::default();
    d.insert("equivalent:balance".into(),Tag::Long(balance));
    d.insert("equivalent:page".into(),Tag::Int(page as i32));
    d.insert("equivalent:pages".into(),Tag::Int(pages as i32));
    d.insert("equivalent:hidden".into(),string(hidden));
    d.insert("equivalent:filter".into(),string(filter));
    d.insert("equivalent:notice".into(),string(notice));
    d.insert("equivalent:rev".into(),Tag::Int(rev as i32));
    gear::apply(&mut icon,d).then_some(icon)
}
fn allowed(h:&dyn ServerHost,p:PlayerRef)->bool {
    matches!(p.game_mode(h),Some(GameMode::Survival|GameMode::Adventure))
}
fn table_allowed(h:&dyn ServerHost,p:PlayerRef)->bool {
    allowed(h,p) || p.game_mode(h)==Some(GameMode::Creative)
}
/// 打开转换桌界面时，不显示也不允许选到手中正在拿的转换桌或便携转换板。
fn table_hidden_slots(h:&dyn Host,p:PlayerRef,source:&Source)->BTreeSet<u32> {
    let mut hidden=BTreeSet::new();
    if let Source::Tablet{slot}=source {hidden.insert(*slot);}
    let inventory=p.inventory_slots(h).unwrap_or_default();
    let mut hands=Vec::with_capacity(2);
    if let Some(slot)=p.selected_slot(h).and_then(|i|u32::try_from(i).ok()) {hands.push(slot);}
    hands.push(40);
    for slot in hands {
        if inventory.iter().any(|(i,s)| *i==slot && matches!(s.item().id(h).as_str(),TABLE|TABLET)) {
            hidden.insert(slot);
        }
    }
    hidden
}
fn say(h:&mut dyn ServerHost,p:PlayerRef,s:impl Into<String>) {
    let _=p.action_bar(h,Text::literal(s.into()));
}
fn tell(h:&mut dyn ServerHost,p:PlayerRef,s:impl Into<String>) {
    let _=p.tell(h,Text::literal(s.into()));
}

impl Equivalent {
    fn render(&self, h:&mut dyn ServerHost, p:PlayerRef, mut v:View, _selection_only:bool) {
        let parsed=match Ledger::load(h,p){ Ok(x)=>x,Err(e)=>{say(h,p,e);return;} };
        let inventory=p.inventory_slots(h).unwrap_or_default();
        validate_sockets(h,&mut v.sockets,&inventory);
        let available=available_emc(h,parsed.total,&v.sockets);
        let mut all=parsed.visible(available);
        if let Some(row)=v.focus { all.retain(|r|r.2<=row.2); }
        let (fuel,matter):(Vec<_>,Vec<_>)=all.into_iter().partition(|r|is_fuel(r.0));
        v.last=(matter.len().saturating_sub(1)/12).max(fuel.len().saturating_sub(1)/4);
        v.page=v.page.min(v.last);
        v.items=[None;PAGE];
        let mut icons=vec![None;SIZE];
        for (i,r) in matter.into_iter().skip(v.page*12).take(12).enumerate()
            .chain(fuel.into_iter().skip(v.page*4).take(4).enumerate().map(|(i,r)|(12+i,r))) {
            if let Some(it)=stack(h,r.0,1) {
                v.items[i]=Some(r);
                icons[i]=Some(decorate(it,r.1,&format!("每件 {} EMC",r.2)));
            }
        }
        let valid=|x:&(u32,ItemStack)|inventory.iter().any(|(i,s)|*i==x.0&&s==&x.1);
        if !v.selected.as_ref().is_some_and(valid){v.selected=None;}
        for (i,x) in v.sockets.iter().enumerate() { icons[RING+i]=x.as_ref().map(|(_,it)|preview(it)); }
        icons[PICKED]=v.selected.as_ref().map(|(_,it)|preview(it));
        icons[FOCUS]=v.focus.and_then(|r|stack(h,r.0,1));
        let hidden=table_hidden_slots(h,p,&v.source);
        let hidden_text=hidden.iter().filter(|s|**s<36).map(|s|s.to_string()).collect::<Vec<_>>().join(",");
        v.rev=v.rev.wrapping_add(1);
        if let Some(icon)=header_icon(h,available,v.page+1,v.last+1,&hidden_text,&parsed.filter,&v.notice,v.rev) {
            icons[UI_HEADER]=Some(icon);
        }
        let title=Text::literal(format!("{UI_MARK}{}|{}|{}|{}|{}|{}",available,v.page+1,v.last+1,hidden_text,parsed.filter,v.notice));
        // 原地刷新：只替换菜单内容，不重开窗口，避免客户端预测把点击的槽位短暂清空。
        if v.window>=0 && h.menu(p.uuid(),v.window).is_some()
            && h.menu_set_items(p.uuid(),v.window,icons.clone()).is_ok() {
            if let Ok(mut screens)=self.screens.lock(){ screens.insert(p.uuid(),v); }
            return;
        }
        match h.open_menu(p.uuid(),ROWS,title,icons,MenuReplace::InPlace) {
            Ok(Some(id)) => {
                v.window=id;
                if let Ok(mut screens)=self.screens.lock(){ screens.insert(p.uuid(),v); }
            }
            _ => say(h,p,"转换桌没有打开"),
        }
    }
    fn start(&self,h:&mut dyn ServerHost,p:PlayerRef,source:Source) {
        if !table_allowed(h,p) {say(h,p,"旁观模式不能使用转换桌");return}
        self.render(h,p,View{source,window:-1,page:0,last:0,selected:None,sockets:std::array::from_fn(|_|None),focus:None,notice:String::new(),items:[None;PAGE],rev:0,flip_tick:0,buy_tick:0},false);
    }
}
fn deposit(h:&mut dyn ServerHost,p:PlayerRef,slot:u32,whole:bool,expected:Option<&ItemStack>,source:&Source,sockets:&mut Sockets)->Result<String,&'static str> {
    let mut new=sockets.clone();
    let message=h.transaction(|h,_| {
        let inv=p.inventory_slots(h).ok_or("无法读取背包")?;
        validate_sockets(h,&mut new,&inv);
        let (_,s)=inv.into_iter().find(|(i,_)|*i==slot).ok_or("空格子不能存入")?;
        if expected.is_some_and(|old|old!=&s) {return Err("所选物品已经变化，请重新选取");}
        let id=s.item().id(h);
        // 0.6.8：手中正在拿的转换桌或便携转换板在界面中隐藏，也不能被选中或出售。
        let hidden=table_hidden_slots(h,p,source);
        if hidden.contains(&slot) && matches!(id.as_str(),TABLE|TABLET) {
            return Err("当前手中的转换桌或便携转换板不能出售");
        }
        let row=emc(&id).ok_or("这件物品没有 EMC 定价")?;
        if bags::has_contents(h,p,&s)?||has_cargo(&s){return Err("请先清空容器里的东西");}
        if id.starts_with("equivalent:") && ["equivalent:stored_emc","equivalent:xp","equivalent:reserve","equivalent:density_emc"]
             .iter().any(|k|gear::number(&s,k)>0) {return Err("请先取出物品内储存的 EMC 或经验");}
        // Sell at base value only. Damage lowers it, cosmetic or enchanted data adds no value.
        let per=if s.is_damaged(){
            let max=h.max_damage(s.item()).filter(|m|*m>0).ok_or("找不到这个物品的耐久上限")?;
            (i64::from(max.saturating_sub(s.damage()))*row.2)/i64::from(max)
        }else{row.2};
        if per==0 {return Err("这件物品损耗后不值 1 EMC");}
        let count=if whole {s.count()} else {1};
        let mut l=Ledger::load(h,p)?;
        let gain=per.checked_mul(i64::from(count)).ok_or("余额已到上限")?;
        let remainder=change_stars(h,p,&mut new,gain,true)?;
        l.total=l.total.checked_add(remainder).filter(|v|*v<=MAX).ok_or("余额已到上限")?;
        let learned=l.learned.insert(row.0);
        p.set_inventory_slot(h,slot,s.shrink(count)).map_err(|_|"背包写入失败，未成交")?;
        l.commit(h,p)?;
        let suffix=if learned{" · 已学习"}else{""};
        Ok(format!("卖出 {} ×{}  +{} EMC{}",row.1,count,gain,suffix))
    })?;
    *sockets=new;
    Ok(message)
}
fn plan_fill(inv:&[Option<ItemStack>;36], item:&ItemStack, max:u32, count:u32)->Option<Vec<(u32,ItemStack)>> {
    let mut left=count;
    let mut out=Vec::new();
    for (i,s) in inv.iter().enumerate() {
        if let Some(s)=s && plain(s) && s.is_stackable_with(item) && s.count()<max && left>0 {
            let n=left.min(max-s.count());
            let mut changed=s.clone();
            changed.grow(n).ok()?;
            out.push((i as u32,changed));
            left-=n;
        }
    }
    for (i,s) in inv.iter().enumerate() {
        if s.is_none() && left>0 {
            let n=left.min(max);
            let mut changed=item.clone();
            changed.set_count(n).ok()?;
            out.push((i as u32,changed));
            left-=n;
        }
    }
    (left==0).then_some(out)
}
fn withdraw(h:&mut dyn ServerHost,p:PlayerRef,row:Row,sockets:&mut Sockets)->Result<String,&'static str> {
    let mut new=sockets.clone();
    let message=h.transaction(|h,_| {
        let mut l=Ledger::load(h,p)?;
        if !l.learned.contains(row.0){return Err("尚未学习该物品");}
        let inventory=p.inventory_slots(h).ok_or("无法读取背包")?;
        validate_sockets(h,&mut new,&inventory);
        let item=stack(h,row.0,1).ok_or("当前版本没有这个物品")?;
        let max=h.max_stack_size(item.item()).filter(|n| (1..=99).contains(n)).ok_or("无法读取叠加上限")?;
        // 每次点击只兑换 1 件。Shift/QuickMove 或触屏修饰键粘住都不能再触发整组购买，避免把 EMC 花光。
        let cost=row.2;
        if available_emc(h,l.total,&new)<cost {return Err("EMC 不足，未扣除");}
        let mut inv:[Option<ItemStack>;36]=std::array::from_fn(|_|None);
        for (i,s) in inventory {
            if let Some(slot)=inv.get_mut(i as usize) { *slot=Some(s); }
        }
        let writes=plan_fill(&inv,&item,max,1).ok_or("背包已满，未扣除 EMC")?;
        let from_bank=cost.min(l.total);
        l.total-=from_bank;
        if change_stars(h,p,&mut new,cost-from_bank,false)?!=0 {return Err("EMC 不足，未扣除");}
        for (i,s) in writes {p.set_inventory_slot(h,i,Some(s)).map_err(|_|"背包写入失败，未扣除 EMC")?;}
        l.commit(h,p)?;
        Ok(String::new())
    })?;
    *sockets=new;
    Ok(message)
}

fn is_fuel(id:&str)->bool {
    let id=id.strip_prefix("minecraft:").unwrap_or("");
    matches!(id,"coal"|"charcoal"|"coal_block"|"blaze_rod"|"blaze_powder"|"dried_kelp_block"|"bamboo"|"lava_bucket"|"stick") ||
    id.ends_with("_log")||id.ends_with("_wood")||id.ends_with("_planks")
}
#[mod_api::horizon_mod]
impl Hooks for Equivalent {
    fn register(&self,r:&mut dyn Registrar,_:&RegistrationContext) {
        machines::register(r);
        pedestal::register(r);
        crafting::register(r);
        nova::register(r);
        for id in gear::ATTACHED {
            let key=r.item_key(id); gear::register_key(key,id); r.item_part(key,gear::GearPart);
        }
    }
    fn register_commands(&self,_:&mut dyn ServerHost,e:&mut RegisterCommandsEvent<'_>) {
        e.commands.extend(gear::commands());
        e.commands.push(Command::new("ee configure"));
        e.commands.extend(["emc","emc search <query:text>","emc clear"].map(Command::new));
        pe_commands::register(e);
    }
    fn run_mod_command(&self,h:&mut dyn ServerHost,e:&mut RunModCommandEvent<'_>)->Flow {
        if e.command.literals.first().map(String::as_str)==Some("ee"){
            if e.command.literals.get(1).map(String::as_str)==Some("craft") && let CommandSource::Player{player,..}=e.source{if !self.bench.open(h,*player){say(h,*player,"请手持贤者之石");}return Flow::Cancel}
            if e.command.literals.get(1).map(String::as_str)==Some("configure") && let CommandSource::Player{player,..}=e.source {
                if !self.config.open(h,*player){say(h,*player,"请手持墨丘利之眼、以太密度宝石或虚空指环");}return Flow::Cancel
            }
            if let CommandSource::Player{player,..}=e.source && let Some(action)=e.command.literals.get(1).map(String::as_str) && armor_parity::command(&self.armor,h,*player,action,e.command.literals.get(2).map(String::as_str)){return Flow::Cancel}
            return gear::command(h,e);
        }
        if e.command.literals.first().map(String::as_str)!=Some("emc") {return Flow::Continue}
        if let Some(flow)=pe_commands::run(h,e) {return flow}
        let CommandSource::Player{player:p,..}=e.source else {return Flow::Cancel};
        let p=*p;
        let query=match e.command.literals.get(1).map(String::as_str) {
            Some("clear")=>String::new(),
            Some("search")=>match e.command.argument("query") {
                Some(CommandArgumentValue::String(s))=>s.trim().to_ascii_lowercase().chars().filter(|c|*c!='|').take(48).collect(),
                _=>return Flow::Cancel
            },
            _=>{tell(h,p,"等价交换：在聊天输入 /emc search 钻石 或 /emc clear，然后打开转换桌。");return Flow::Cancel;}
        };
        let result=h.transaction(|h,_| {
            let mut l=Ledger::load(h,p)?; l.filter=query.clone(); l.commit(h,p)
        });
        match result {
            Ok(())=>{
                let view=self.screens.lock().ok().and_then(|m|m.get(&p.uuid()).cloned());
                if let Some(mut v)=view && h.menu(p.uuid(),v.window).is_some() && v.source.valid(h,p) {
                    v.page=0;self.render(h,p,v,false);
                } else if query.is_empty() {tell(h,p,"搜索已清除。");}
                else {tell(h,p,format!("已设搜索「{}」。再次打开转换桌查看。",query));}
            },
            Err(e)=>tell(h,p,e)
        }
        Flow::Cancel
    }
    #[listener(priority = -100)]
    fn right_click_block(&self,side:HostSide<'_>,e:&mut RightClickBlockEvent<'_>)->Flow {
        let HostSide::Server(h)=side else{return Flow::Continue};
        let Some(p)=h.player(e.click.player) else {return Flow::Continue};
        if machines::click(h,e.click,p)||pedestal::click(h,p,e.click)||nova::click(h,p,e.click)||accessories::use_block(h,p,e.click){*e.cancellation_result=InteractionResult::Consume;return Flow::Cancel}
        let Some(d)=p.dimension(h) else{return Flow::Continue};
        let source=Source::Block{dimension:d.to_string(),pos:e.click.pos};
        if !source.valid(h,p) {return Flow::Continue}
        self.start(h,p,source);
        *e.cancellation_result=InteractionResult::Consume;
        Flow::Cancel
    }
    fn right_click_item(&self,side:HostSide<'_>,e:&mut RightClickItemEvent<'_>)->Flow {
        let HostSide::Server(h)=side else{return Flow::Continue};
        let Some(p)=h.player(e.click.player) else{return Flow::Continue};
        if e.click.hand==Hand::Main && e.click.stack.item().id(h)=="equivalent:philosophers_stone" && p.entity().is_shift_key_down(h)==Some(true) && self.bench.open(h,p){*e.cancellation_result=InteractionResult::Consume;return Flow::Cancel}
        let density=matches!(e.click.stack.item().id(h).as_str(),"equivalent:gem_of_eternal_density"|"equivalent:void_ring");
        if (e.click.hand==Hand::Main && density != (p.entity().is_shift_key_down(h)==Some(true)) && self.config.open(h,p)) || self.bags.open(h,p,e.click.stack)||accessories::use_item(h,p,e.click){*e.cancellation_result=InteractionResult::Consume;return Flow::Cancel}
        if e.click.stack.item().id(h)!=TABLET {return Flow::Continue}
        let Some(slot)= (match e.click.hand {
            Hand::Main => p.selected_slot(h).and_then(|i|u32::try_from(i).ok()),
            Hand::Off => Some(40),
        }) else {return Flow::Continue};
        if p.inventory_slots(h).and_then(|slots| slots.into_iter().find(|(i,_)|*i==slot))
            .is_none_or(|(_,s)| s.item().id(h)!=TABLET) {return Flow::Continue}
        self.start(h,p,Source::Tablet{slot});
        *e.cancellation_result=InteractionResult::Consume;
        Flow::Cancel
    }
    /// The engine's own container hooks: a menu opens for a player whoever asked
    /// for it, so this hears a mod container the engine opened itself, and the
    /// chest's lid follows the menu, not this mod's `open_menu`.
    fn player_container_open(&self,h:&mut dyn ServerHost,e:&mut PlayerContainerOpenEvent<'_>){
        let Some(pos)=e.pos else{return};
        let Some(l)=h.level(e.dimension) else{return};
        let Some(state)=l.block_state(h,pos) else{return};
        if !machines::is_machine(&state.block().id(h)){return}
        let chest=machines::is_chest(&state.block().id(h));
        chest::opened(h,e.player,e.dimension,pos,chest);
    }
    fn player_container_close(&self,h:&mut dyn ServerHost,e:&mut PlayerContainerCloseEvent<'_>){
        chest::closed(h,e.player);
    }
    fn menu_closed(&self,h:&mut dyn ServerHost,e:&mut MenuClosedEvent) {
        self.bags.close(e.uuid,e.window);
        self.bench.close(e.uuid,e.window);
        self.config.close(e.uuid,e.window);
        // A chest lid, and the read-only bag preview a click may have moved things in.
        chest::closed(h,e.uuid);
        bags::forget(e.uuid,e.window);
        if let Ok(mut screens)=self.screens.lock() && screens.get(&e.uuid).is_some_and(|v|v.window==e.window) {
            screens.remove(&e.uuid);
        }
    }
    fn menu_clicked(&self,h:&mut dyn ServerHost,e:&mut MenuClickedEvent) {
        // A `showbag` preview is read-only: put the snapshot back before anything else reads it.
        if bags::restore(h,e.uuid,e.window){return}
        if self.bags.click(h,e)||self.bench.click(h,e)||self.config.click(h,e){return}
        if !matches!(e.mode,0|1) || !matches!(e.button,0|1) || !(0..SIZE as i32+36).contains(&e.slot) {return}
        let Some(mut v)=self.screens.lock().ok().and_then(|s|s.get(&e.uuid).cloned())
            .filter(|v|v.window==e.window) else {return};
        if h.menu(e.uuid,e.window).is_none() {return}
        let Some(p)=h.player(e.uuid) else {return};
        if !table_allowed(h,p)||!v.source.valid(h,p) {h.close_menu(e.uuid);return}
        let hidden=table_hidden_slots(h,p,&v.source);
        let msg=match e.slot {
            i @ 0..=15 => {
                // 只接受普通点击（mode 0）。翻页后 3 刻内以及同一刻只允许最多兑换 1 件：
                // 触屏/引擎若把一次点击扩成整页多槽 QuickMove 或批量点击，也不能把整页买下。
                let now=self.now();
                if e.mode!=0 || now.saturating_sub(v.flip_tick)<3 || v.buy_tick==now { return; }
                let Some(row)=v.items[i as usize] else{return};
                v.buy_tick=now;
                withdraw(h,p,row,&mut v.sockets)
            }
            i @ 20..=27=>{
                let j=(i-20) as usize;
                if let Some((slot,stack))=v.selected.take() {
                    if gear::star_amount(h,&stack).is_none(){v.selected=Some((slot,stack));v.notice="左侧储能格只能放单个克莱因之星".into();}
                    else {
                        for other in &mut v.sockets {if other.as_ref().is_some_and(|(i,_)|*i==slot){*other=None;}}
                        v.selected=v.sockets[j].replace((slot,stack));
                        v.notice.clear();
                    }
                }else{v.selected=v.sockets[j].take();v.notice.clear();}
                v.page=0;self.render(h,p,v,false);return;
            }
            42=>{
                v.focus=if let Some((_,s))=v.selected.take(){emc(&s.item().id(h))}else{None};
                v.page=0;self.render(h,p,v,false);return;
            }
            43=>{ v.selected=None;v.notice.clear();self.render(h,p,v,true);return; }
            44=>{
                let Some((slot,s))=v.selected.take() else {v.notice="先点背包物品，再点火焰出售".into();self.render(h,p,v,false);return};
                if gear::star(&s.item().id(h)) && e.mode!=1 {
                    // Hand transfer and sockets are two views of the same slots.
                    for other in &mut v.sockets {if other.as_ref().is_some_and(|(i,_)|*i==slot){*other=None;}}
                    gear::star_transfer(h,p,slot,&s,e.button==1)
                }else{deposit(h,p,slot,e.mode==1||e.button!=1,Some(&s),&v.source,&mut v.sockets)}
            }
            PREVIOUS if v.page>0=>{v.notice.clear();v.page-=1;v.flip_tick=self.now();self.render(h,p,v,false);return},
            CLEAR_SEARCH=>{
                let r=h.transaction(|h,_|{let mut l=Ledger::load(h,p)?;l.filter.clear();l.commit(h,p)});
                if let Err(e)=r {say(h,p,e);return}
                v.notice.clear();v.page=0;self.render(h,p,v,false);return;
            }
            NEXT_PAGE if v.page<v.last=>{v.notice.clear();v.page+=1;v.flip_tick=self.now();self.render(h,p,v,false);return},
            i if player_menu_inventory_slot(i,SIZE).is_some()=>{
                let slot=player_menu_inventory_slot(i,SIZE).unwrap();
                if hidden.contains(&slot) {return;}
                if e.mode==1 {
                    let star=p.inventory_slots(h).and_then(|inv|inv.into_iter().find(|(i,s)|*i==slot&&gear::star_amount(h,s).is_some()));
                    if let Some(star)=star {
                        if v.sockets.iter().flatten().any(|(i,_)|*i==slot){return}
                        let Some(cell)=v.sockets.iter_mut().find(|x|x.is_none())else{say(h,p,"左侧储能格已满");return};
                        *cell=Some(star);v.notice.clear();self.render(h,p,v,false);return
                    }
                    deposit(h,p,slot,true,None,&v.source,&mut v.sockets)
                }
                else {
                    let got=p.inventory_slots(h).and_then(|s|s.into_iter().find(|(i,_)|*i==slot));
                    v.selected=got;
                    self.render(h,p,v,true);return;
                }
            },
            _=>return
        };
        match msg {
            // 买入/卖出成功不再显示底部提示条，只保留 EMC 不足、背包已满等失败原因。
            Ok(_)=>{v.notice.clear(); self.render(h,p,v,false);},
            Err(e)=>{v.notice=e.into();self.render(h,p,v,false);}
        }
    }
    fn client_tick_pre(&self,h:&mut dyn ClientHost,_:&mut ClientTickPreEvent) {gui::tick(&self.ui,h);armor_parity::client_tick(&self.armor,h);}
    fn screen_render_pre(&self,_:&dyn ClientHost,e:&mut ScreenRenderPreEvent<'_>)->Flow{
        if e.screen.id=="inventory" && gui::is_table(e.screen){e.cancelled=true;Flow::Cancel}else{Flow::Continue}
    }
    fn screen_render_post(&self,h:&dyn ClientHost,e:&mut ScreenRenderPostEvent<'_>){gui::render(&self.ui,h,e);}
    fn screen_mouse_button_pressed_pre(&self,h:&dyn ClientHost,e:&mut ScreenMouseButtonPressedPreEvent<'_>)->Flow {
        gui::mouse(&self.ui,h,e.screen,e.button,e.modifiers,false)
    }
    fn screen_mouse_button_released_pre(&self,h:&dyn ClientHost,e:&mut ScreenMouseButtonReleasedPreEvent<'_>)->Flow {
        gui::mouse(&self.ui,h,e.screen,e.button,e.modifiers,true)
    }
    fn screen_char_typed_pre(&self,_:&dyn ClientHost,e:&mut ScreenCharTypedPreEvent<'_>)->Flow{
        gui::character(&self.ui,e.screen,e.c)
    }
    fn screen_key_pressed_pre(&self,_:&dyn ClientHost,e:&mut ScreenKeyPressedPreEvent<'_>)->Flow {
        gui::key(&self.ui,e.screen,e.key)
    }

    fn player_destroyed_block(&self,h:&mut dyn ServerHost,e:&mut PlayerDestroyedBlockEvent){gear::on_break(&self.gear,h,e);}
    fn server_tick(&self,h:&mut dyn ServerHost,e:&mut ServerTickEvent<'_>){
        self.clock.fetch_add(1,Ordering::Relaxed);
        // Overrides live in the world's data folder, so they are read once the world they
        // belong to is up, and again when a different world starts its clock over.
        custom_emc::ensure_loaded(h);
        gear::server_tick(&self.gear,h,e);machines::flush(h);pedestal::flush(h);if bolts::pending(){bolts::sweep(h);}}

    fn item_attribute_modifier(&self,e:&mut ItemAttributeModifierEvent<'_>){gear::attribute(e);}
    /// 任意界面里悬停物品时，在物品描述末尾追加本模组的 EMC 定价。
    fn item_tooltip(&self,h:&dyn ClientHost,e:&mut ItemTooltipEvent<'_>){
        let id=e.stack.item().id(h);
        if let Some((_,_,price))=emc(&id) {
            e.lines.push((Text::literal(format!("EMC：{price}")),u32::MAX));
        }
    }
    #[listener(priority = -100)]
    fn use_item_on_block(&self,side:HostSide<'_>,e:&mut UseItemOnBlockEvent<'_>)->Flow{
        if matches!(e.phase,UsePhase::ItemAfterBlock) && let HostSide::Server(h)=side{
            gear::remember_block(&self.gear,h,e.click);
        }
        Flow::Continue
    }
    fn living_entity_use_item_start(&self,side:HostSide<'_>,e:&mut LivingEntityUseItemStartEvent<'_>)->Flow{
        gear::start_use(&self.gear,side,e)
    }
    fn living_entity_use_item_tick(&self,side:HostSide<'_>,e:&mut LivingEntityUseItemTickEvent<'_>)->Flow{
        if let HostSide::Server(h)=side{gear::hold_use(&self.gear,h,e);}
        Flow::Continue
    }
    fn living_entity_use_item_stop(&self,side:HostSide<'_>,e:&mut LivingEntityUseItemStopEvent<'_>)->Flow{
        if let HostSide::Server(h)=side{gear::stop_use(&self.gear,h,e);}
        Flow::Continue
    }
    fn player_break_speed(&self,h:HostSide<'_>,e:&mut PlayerBreakSpeedEvent)->Flow{gear::speed(h,e)}
    fn player_tick_post(&self,h:HostSide<'_>,e:&mut PlayerTickPostEvent){gear::armor_tick(&self.gear,&self.armor,h,e.player);}
    fn player_logged_out(&self,h:&mut dyn ServerHost,e:&mut PlayerLoggedOutEvent<'_>){gear::logout(&self.gear,h,e.player);armor_parity::logout(&self.armor,e.player);}
    fn living_incoming_damage(&self,_:&mut dyn LevelRandomHost,e:&mut LivingIncomingDamageEvent<'_>)->Flow{gear::incoming(&self.gear,e)}
    fn living_jump(&self,_:&dyn LoopContext,e:&mut LivingJumpEvent<'_>){armor_parity::jump(&self.armor,e);}
    fn attack_entity(&self,h:&mut dyn ServerHost,_:&mut AttackEntityEvent<'_>)->Flow{
        if let Some(p)=h.players().acting_player() && powers::attack(h,p){return Flow::Cancel}
        Flow::Continue
    }
    fn hears_projectile_impacts(&self,_:&dyn Host,e:&mut HearsProjectileImpactsEvent){e.hears|=bolts::pending();}
    fn projectile_impact(&self,h:&mut dyn ServerHost,e:&mut ProjectileImpactEvent<'_>)->Flow{bolts::impact(h,e);Flow::Continue}


}
