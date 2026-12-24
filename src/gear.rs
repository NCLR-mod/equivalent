use mod_api::*;
use std::{collections::{BTreeMap,BTreeSet,VecDeque},sync::Mutex};
use crate::{Ledger,MAX,cmp,tell,say};

#[derive(Clone,Copy,Eq,PartialEq,Debug)]
pub enum Kind {Pick,Axe,Shovel,Hoe,Sword,Shears,Hammer,Katar,Star}
#[derive(Clone,Copy,Eq,PartialEq,Debug)]
pub struct Tool {pub rank:u8,pub kind:Kind}
impl Tool {
    fn max(self)->i32 {if matches!(self.kind,Kind::Katar|Kind::Star){4}else{self.rank as i32+1}}
    fn modes(self)->&'static [&'static str]{match self.kind {
        Kind::Pick|Kind::Star=>&["单方块","纵向","横向","向前"],
        Kind::Katar=>&["虐杀敌对生物","虐杀一切生物"],
        Kind::Sword if self.rank==2=>&["虐杀敌对生物","虐杀一切生物"],
        Kind::Sword=>&["虐杀敌对生物"],
        _=>&["普通"],
    }}
    fn tags(self)->&'static [&'static str]{match self.kind{
        Kind::Pick=>&["minecraft:mineable/pickaxe"],
        Kind::Hammer=>&["equivalent:mineable/hammer","minecraft:mineable/pickaxe"],
        Kind::Shovel=>&["minecraft:mineable/shovel"],
        Kind::Star=>&["equivalent:mineable/morning_star","minecraft:mineable/pickaxe","minecraft:mineable/shovel"],
        Kind::Shears=>&["minecraft:leaves","minecraft:wool"],
        Kind::Katar|Kind::Axe=>&["minecraft:logs"],
        _=>&[],
    }}
}
pub fn tool(id:&str)->Option<Tool>{
    let id=id.strip_prefix("equivalent:")?;
    let (tier,k)=id.split_once('_')?;
    let rank=match tier{"dm"=>1,"rm"=>2,_=>return None};
    let kind=match k {
        "pick"=>Kind::Pick,"axe"=>Kind::Axe,"shovel"=>Kind::Shovel,"hoe"=>Kind::Hoe,
        "sword"=>Kind::Sword,"shears"=>Kind::Shears,"hammer"=>Kind::Hammer,
        "katar" if rank==2=>Kind::Katar,"morning_star" if rank==2=>Kind::Star,_=>return None,
    };
    Some(Tool{rank,kind})
}
pub(crate) fn data(s:&ItemStack)->Compound {
    s.components().and_then(|c|cmp(c.as_nbt(),"minecraft:custom_data")).unwrap_or_default()
}
pub(crate) fn number(s:&ItemStack,id:&str)->i64 {
    match data(s).get(&id.into()) {Some(Tag::Int(n))=>i64::from(*n),Some(Tag::Long(n))=>*n,_=>0}
}
pub(crate) fn apply(s:&mut ItemStack,d:Compound)->bool {
    let mut patch=Compound::default();
    patch.insert("minecraft:custom_data".into(),Tag::Compound(d));
    s.apply_components(&patch).is_ok()
}
pub(crate) fn stored(s:&ItemStack)->i64 {number(s,"equivalent:stored_emc")}
pub(crate) fn charge(t:Tool,s:&ItemStack)->i32 {number(s,"equivalent:charge").clamp(0,i64::from(t.max())) as i32}
fn mode_key(t:Tool)->&'static str{if matches!(t.kind,Kind::Katar|Kind::Sword){"equivalent:attack_mode"}else{"equivalent:mode"}}
fn mode(t:Tool,s:&ItemStack)->usize {number(s,mode_key(t)).clamp(0,t.modes().len() as i64-1) as usize}
pub(crate) fn held(h:&dyn Host,p:PlayerRef)->Option<(u32,ItemStack)> {
    let slot=u32::try_from(p.selected_slot(h)?).ok()?;
    if slot>=9{return None}
    Some((slot,h.living(p.entity())?.hand_item(h,Hand::Main)?))
}
fn memo<T>(m:&Mutex<T>)->std::sync::MutexGuard<'_,T>{m.lock().unwrap_or_else(|e|e.into_inner())}

#[derive(Clone,Copy)]
pub(crate) enum Target { Tool, Tag(&'static str), Vein(BlockKey), VeinScan }
struct Work {
 uuid:u128, dim:LevelRef, item:ItemStack, spec:Tool, origin:[i32;3],
 wanted:VecDeque<([i32;3],Option<BlockKey>)>, target:Target, seen:BTreeSet<[i32;3]>, remaining:u32,
}
#[derive(Default)]
pub struct State {
    work:VecDeque<Work>,
    using:BTreeMap<u128,Press>,
    clicked:BTreeMap<u128,BlockUse>,
    executing:Option<u128>,
    armor:BTreeMap<u32,(u128,[u8;4])>,
    step:BTreeSet<u128>,
}
fn add(mut p:[i32;3],axis:usize,n:i32)->[i32;3] {
    p[axis]=p[axis].saturating_add(n);
    p
}
pub(crate) fn queue_area(state:&Mutex<State>,p:PlayerRef,dim:LevelRef,item:ItemStack,spec:Tool,origin:[i32;3],points:Vec<[i32;3]>,target:Target)->bool{
 let mut s=memo(state);
 if points.is_empty()||s.executing.is_some()||s.work.len()>=8||s.work.iter().any(|w|w.uuid==p.uuid()){return false}
 s.work.push_back(Work{uuid:p.uuid(),dim,item,spec,origin,wanted:points.into_iter().map(|pos|(pos,None)).collect(),target,seen:BTreeSet::new(),remaining:4096});
 true
}
pub fn on_break(state:&Mutex<State>,h:&mut dyn ServerHost,e:&PlayerDestroyedBlockEvent){
 let Some(p)=h.players().acting_player() else{return};
 if memo(state).executing.is_some()||p.game_mode(h)!=Some(GameMode::Survival)||e.block_entity.is_some(){return}
 let Some((_,item))=held(h,p) else{return};
 let Some(spec)=tool(&item.item().id(h)) else{return};
 let m=mode(spec,&item);
 if m==0||!matches!(spec.kind,Kind::Pick|Kind::Star)||!spec.tags().iter().any(|tag|h.block_in_tag(e.state.block(),tag)==Some(true)){return}
 let Some(dim)=p.level(h)else{return};
 let Some(view)=p.entity().view_vector(h)else{return};
 let face=(0..3).max_by(|a,b|view[*a].abs().total_cmp(&view[*b].abs())).unwrap_or(2);
 let side=if face==1{if view[0].abs()>view[2].abs(){2}else{0}}else{2-face};
 let sign=if view[face].is_sign_negative(){-1}else{1};
 let points=match m {1=>vec![add(e.pos,1,-1),add(e.pos,1,1)],2=>vec![add(e.pos,side,-1),add(e.pos,side,1)],3=>vec![add(e.pos,face,sign),add(e.pos,face,2*sign)],_=>return};
 let _=queue_area(state,p,dim,item,spec,e.pos,points,Target::Tool);
}
pub fn server_tick(state:&Mutex<State>,h:&mut dyn ServerHost,e:&ServerTickEvent<'_>){
 if !matches!(e.phase,ServerTickPhase::ServerTickEnd{world_running:true}){return}
 let Some(mut w)=memo(state).work.pop_front() else{return};
 let Some(p)=h.player(w.uuid)else{return};
 if !matches!(p.game_mode(h),Some(GameMode::Survival|GameMode::Creative))||p.level(h)!=Some(w.dim)||p.may_build(h)!=Some(true)
     ||held(h,p).is_none_or(|(_,s)|s!=w.item){return}
 let Some(eye)=p.entity().eye_position(h)else{return};
 if (0..3).map(|i|(eye[i]-f64::from(w.origin[i])-0.5).powi(2)).sum::<f64>()>100.{return}
 memo(state).executing=Some(w.uuid);
 let mut done=0;
 for _ in 0..640{
  let Some((pos,hint))=w.wanted.pop_front()else{break};
  if w.seen.contains(&pos)||!w.dim.is_loaded(h,pos){continue}
  let Some(st)=w.dim.block_state(h,pos)else{continue};
  let k=st.block();let id=k.id(h);
  let eligible=if let Some(expect)=hint{k==expect}else{match w.target{
   Target::Tool=>w.spec.tags().iter().any(|tag|h.block_in_tag(k,tag)==Some(true)),
   Target::Tag(tag)=>h.block_in_tag(k,tag)==Some(true),
   Target::Vein(ore)=>k==ore,
   Target::VeinScan=>crate::tool_actions::is_ore(h,k),
  }};
  if !eligible||matches!(id.as_str(),"minecraft:air"|"minecraft:cave_air"|"minecraft:void_air"|"minecraft:water"|"minecraft:lava")
     ||w.dim.block_state(h,pos)!=Some(st)||h.block_entity(w.dim,pos).is_some()
     ||h.block_states().destroy_speed(st).is_none_or(|v|!(0.0..=65.0).contains(&v)){continue}
  w.seen.insert(pos);
  if p.destroy_block(h,pos,false){
   w.remaining-=1;done+=1;
   if matches!(w.target,Target::Vein(_)|Target::VeinScan){
    for axis in 0..3{for sign in [-1,1]{
     let next=add(pos,axis,sign);
     if (0..3).all(|i|next[i].abs_diff(w.origin[i])<=32)&&!w.seen.contains(&next){w.wanted.push_back((next,Some(k)));}
    }}
   }
   if w.remaining==0{w.wanted.clear();break}
   if done==24{break}
  }
 }
 let mut s=memo(state);s.executing=None;
 if !w.wanted.is_empty(){s.work.push_back(w);}
}

pub fn speed(side:HostSide<'_>,e:&mut PlayerBreakSpeedEvent)->Flow{
    let h:&dyn Host=match side{HostSide::Server(h)=>h,HostSide::Client(h)=>h};
    if e.new_speed<=1.0||e.new_speed>=1_000_000.0{return Flow::Continue}
    let Some(l)=h.entity(e.player).and_then(|p|h.living(p)) else{return Flow::Continue};
    let Some(s)=l.hand_item(h,Hand::Main)else{return Flow::Continue};
    let Some(t)=tool(&s.item().id(h))else{return Flow::Continue};
    e.new_speed+=charge(t,&s) as f32*if t.rank==1{12.0}else{14.0};
    Flow::Continue
}

#[derive(Default)]
pub struct GearPart;
#[mod_api::horizon_part]
impl ItemPart for GearPart {
    fn use_duration(&self,h:&dyn Host,e:&mut UseDurationEvent<'_>){
        if tool(&e.stack.item().id(h)).is_some(){e.duration=USE_DURATION;}
    }
    fn can_perform_action(&self,h:&dyn Host,e:&mut CanPerformActionEvent<'_>){
        if matches!(e.ability,"shears_harvest"|"shears_carve")
            && tool(&e.stack.item().id(h)).is_some_and(|t|matches!(t.kind,Kind::Shears|Kind::Katar)){
            e.can_perform=true;
        }
    }
    fn tooltip(&self,h:&dyn ClientHost,e:&mut TooltipEvent<'_>){
        let id=e.stack.item().id(h);
        if let Some(t)=tool(&id){
            e.lines.push((Text::literal(format!("{} · 充能 {}/{}",t.modes()[mode(t,e.stack)],charge(t,e.stack),t.max())),0xffa877d6));
            e.lines.push((Text::literal("轻点空气充能 · 轻点方块切模式 · 长按施放"),0xffaaaaaa));
        }else if let Some(max)=star_cap(&id){
            e.lines.push((Text::literal(format!("储能：{} / {} EMC",stored(e.stack).clamp(0,max),max)),0xff83e6cf));
            e.lines.push((Text::literal("在转换桌操作：左键火焰存入，右键火焰取回。"),0xffaaaaaa));
        }
    }
}
static CHARGE_MELEE:Mutex<Vec<(ItemKey,Tool)>>=Mutex::new(Vec::new());
pub fn register_key(k:ItemKey,id:&str){
 if let Some(t)=tool(id).filter(|t|matches!(t.kind,Kind::Sword|Kind::Katar|Kind::Hammer|Kind::Star)){
  let mut list=memo(&CHARGE_MELEE);
  if !list.iter().any(|(key,_)|*key==k){list.push((k,t));}
 }
}
pub fn attribute(e:&mut ItemAttributeModifierEvent<'_>){
 let Some(t)=memo(&CHARGE_MELEE).iter().find(|(k,_)|*k==e.stack.item()).map(|(_,t)|*t)else{return};
 let n=charge(t,e.stack);
 if n>0{e.modifiers.add(Identifier::parse("minecraft:attack_damage").unwrap(),
    AttributeModifier::new(Identifier::parse("equivalent:charge_damage").unwrap(),f64::from(n),AttributeOperation::AddValue),
    EquipmentSlotGroup::MainHand);}
}
pub const ATTACHED:&[&str]=&[
    "equivalent:dm_pick","equivalent:dm_axe","equivalent:dm_shovel","equivalent:dm_hoe","equivalent:dm_sword","equivalent:dm_shears","equivalent:dm_hammer",
    "equivalent:rm_pick","equivalent:rm_axe","equivalent:rm_shovel","equivalent:rm_hoe","equivalent:rm_sword","equivalent:rm_shears","equivalent:rm_hammer",
    "equivalent:rm_katar","equivalent:rm_morning_star",
    "equivalent:klein_star_ein","equivalent:klein_star_zwei","equivalent:klein_star_drei","equivalent:klein_star_vier","equivalent:klein_star_sphere","equivalent:klein_star_omega"
];

pub(crate) fn star_cap(id:&str)->Option<i64>{Some(match id.strip_prefix("equivalent:klein_star_")?{
    "ein"=>50_000,"zwei"=>200_000,"drei"=>800_000,"vier"=>3_200_000,"sphere"=>12_800_000,"omega"=>51_200_000,
    _=>return None
})}
pub fn star_transfer(h:&mut dyn ServerHost,p:PlayerRef,slot:u32,expected:&ItemStack,out:bool)->Result<String,&'static str>{
    h.transaction(|h,_|{
        let (_,mut item)=p.inventory_slots(h).ok_or("无法读取背包")?.into_iter()
            .find(|(i,_)|*i==slot).ok_or("克莱因之星已不在所选位置")?;
        if &item!=expected {return Err("所选物品已改变，请重选");}
        let cap=star_cap(&item.item().id(h)).ok_or("不是克莱因之星")?;
        if item.count()!=1 {return Err("请分开堆叠的克莱因之星");}
        let mut l=Ledger::load(h,p)?;
        let value=stored(&item).clamp(0,cap);
        let delta=if out{-value.min(MAX-l.total)}else{(cap-value).min(l.total)};
        if delta==0 {return Err(if out{"星中没有可取出的 EMC"}else{"星已充满，或桌内余额不足"});}
        if !write_star(&mut item,value+delta){return Err("无法写入星的储能");}
        l.total-=delta;
        p.set_inventory_slot(h,slot,Some(item)).map_err(|_|"背包写入失败，未转移")?;
        l.commit(h,p)?;
        Ok(format!("星内储能：{} / {} EMC",value+delta,cap))
    })
}
pub(crate) fn star_amount(h:&dyn Host,stack:&ItemStack)->Option<(i64,i64)>{
    if stack.count()!=1{return None}
    let cap=star_cap(&stack.item().id(h))?;
    Some((stored(stack).clamp(0,cap),cap))
}
pub(crate) fn write_star(item:&mut ItemStack,value:i64)->bool{
    let mut custom=data(item);
    if value==0{custom.remove(&"equivalent:stored_emc".into());}
    else{custom.insert("equivalent:stored_emc".into(),Tag::Long(value));}
    if custom.is_empty(){
        let mut patch=item.components().map(Compound::from).unwrap_or_default();
        patch.remove(&"minecraft:custom_data".into());
        item.set_components(patch).is_ok()
    }else{apply(item,custom)}
}
pub fn star(id:&str)->bool{star_cap(id).is_some()}
pub fn star_label(h:&dyn Host,s:&ItemStack)->Option<String>{
   let cap=star_cap(&s.item().id(h))?;
   Some(format!("{} / {} EMC",stored(s).clamp(0,cap),cap))
}

const LEASE:&str="equivalent:flight_lease";
fn lease(h:&mut dyn ServerHost,p:PlayerRef,enabled:bool) {
    let Some(mut a)=p.abilities(h) else{return};
    let Some(mut data)=p.persistent_data(h) else{return};
    let flag=data.contains_key(&LEASE.into());
    if !matches!(p.game_mode(h),Some(GameMode::Survival|GameMode::Adventure)){
        if flag{data.remove(&LEASE.into());let _=p.set_persistent_data(h,data);}
        return
    }
    if enabled && !a.may_fly {
        data.insert(LEASE.into(),Tag::Byte(1));
        if p.set_persistent_data(h,data).is_ok(){
            a.may_fly=true;let _=p.set_abilities(h,a);
        }
    }else if !enabled && flag {
        a.may_fly=false;a.flying=false;
        if p.set_abilities(h,a){data.remove(&LEASE.into());let _=p.set_persistent_data(h,data);}
    }
}
pub(crate) fn effect(h:&mut dyn ServerHost,l:LivingRef,id:&str,duration:i32){
    if let Some(key)=h.effect_key(id) {
        let _=l.add_effect(h,&ActiveEffect::new(key,duration,0,true,false,false));
    }
}
const STEP_ATTRIBUTE:&str="minecraft:step_height";
const STEP_FLAG:&str="equivalent:step_assist";
fn step_assist(state:&Mutex<State>,h:&mut dyn ServerHost,p:PlayerRef,l:LivingRef,enabled:bool){
 let uuid=p.uuid();
 if memo(state).step.contains(&uuid)==enabled{return}
 let name=Identifier::parse("equivalent:gem_step").unwrap();
 if enabled {
  if l.replace_attribute_modifier(h,STEP_ATTRIBUTE,AttributeModifier::new(name,0.4,AttributeOperation::AddValue),ModifierLifetime::Transient){memo(state).step.insert(uuid);}
 }else{
  let _=l.remove_attribute_modifier(h,STEP_ATTRIBUTE,&name);memo(state).step.remove(&uuid);
 }
}
pub fn armor_tick(state:&Mutex<State>,armor:&crate::armor_parity::State,side:HostSide<'_>,p:PlayerRef){
    let HostSide::Server(h)=side else{return};
    let n=crate::armor_parity::server_now(armor,h,p);
    let Some(l)=h.living(p.entity())else{return};
    let eq=[EquipmentSlot::Head,EquipmentSlot::Chest,EquipmentSlot::Legs,EquipmentSlot::Feet].map(|slot|l.equipment(h,slot));
    let ids=std::array::from_fn(|i|eq[i].as_ref().map_or(0,|s|crate::armor_parity::tier(i,&s.item().id(h))));
    let mut lock=memo(state);
    if ids==[0;4] {lock.armor.remove(&p.entity().id());}
    else{lock.armor.insert(p.entity().id(),(p.uuid(),ids));}
    drop(lock);
    crate::armor_parity::tick(armor,h,p,l,&eq,ids,n);
    step_assist(state,h,p,l,ids[3]==3&&eq[3].as_ref().is_some_and(|s|number(s,STEP_FLAG)>0));
    if n%10==0{let ring=crate::accessories::inventory_tick(h,p,n);lease(h,p,ids[3]==3||ring);}
}
pub fn logout(state:&Mutex<State>,h:&mut dyn ServerHost,uuid:u128){
    let mut s=memo(state);
    s.using.remove(&uuid);
    s.clicked.remove(&uuid);
    s.armor.retain(|_,(p,_)|*p!=uuid);
    s.work.retain(|j|j.uuid!=uuid);
    drop(s);
    if let Some(p)=h.player(uuid){
      if let Some(l)=h.living(p.entity()){step_assist(state,h,p,l,false);}
      lease(h,p,false);
    }
    memo(state).step.remove(&uuid);
}
pub fn incoming(state:&Mutex<State>,e:&mut LivingIncomingDamageEvent<'_>)->Flow{
    if e.kind!="minecraft:player"{return Flow::Continue}
    let Some((_,ids))=u32::try_from(e.entity).ok().and_then(|id|memo(state).armor.get(&id).copied()) else{return Flow::Continue};
    crate::armor_parity::damage(ids,e)
}
fn sound(h:&mut dyn ServerHost,p:PlayerRef,id:&str,pitch:f32){
 if let (Some(l),Some(at))=(p.level(h),p.entity().position(h)){let _=l.play_sound(h,id,at,SoundSource::Players,1.,pitch);}
}
fn sweep(h:&mut dyn ServerHost,p:PlayerRef,t:Tool,item:&ItemStack) {
 if !matches!(t.kind,Kind::Sword|Kind::Katar)||!crate::allowed(h,p){return}
 let group=item.item().id(h);
 if p.item_cooldown_percent(h,&group).unwrap_or(0.)>0.||p.attack_strength_scale(h,0.).is_some_and(|v|v<0.99){return}
 let (Some(level),Some(at))=(p.level(h),p.entity().position(h))else{return};
 let r=f64::from(charge(t,item))*2.5;
 let min=[at[0]-r-0.3,at[1]-r,at[2]-r-0.3];
 let max=[at[0]+r+0.3,at[1]+r+1.8,at[2]+r+0.3];
 let Some(near)=level.entities_in(h,min,max)else{return};
 let dmg=if t.kind==Kind::Katar{1000.}else if t.rank==2{16.}else{12.};
 let all=mode(t,item)>0;
 let mut n=0;
 for ent in near{
  if ent==p.entity()||!h.living(ent).is_some_and(|l|l.health(h).is_some_and(|hp|hp>0.)){continue}
  let Some(id)=ent.kind(h).map(|k|k.id(h))else{continue};
  if !all&&!crate::powers::hostile(h,ent){continue}
  if id=="minecraft:player" && !ent.uuid(h).and_then(|u|h.player(u)).is_some_and(|target|p.can_harm(h,target)==Some(true)){continue}
  if ent.hurt(h,"minecraft:player_attack",dmg,Some(p.entity()),Some(p.entity()))==Some(true){n+=1;}
 }
 if n>0{
  let _=p.set_item_cooldown(h,&group,12);
  sound(h,p,"equivalent:power",1.);
 }
}
fn gem_command(h:&mut dyn ServerHost,p:PlayerRef,action:&str)->bool{
 if action!="step"{return false}
 let Some((slot,item))=p.inventory_slots(h).and_then(|i|i.into_iter().find(|(j,s)|*j==36&&s.item().id(h)=="equivalent:gem_boots"))else{
  say(h,p,"请先穿上宝石靴");return true
 };
 let on=number(&item,STEP_FLAG)==0;
 if crate::accessories::set_flag(h,p,slot,item,STEP_FLAG,i64::from(on)){say(h,p,if on{"宝石靴自动跨一格：开"}else{"宝石靴自动跨一格：关"});}
 true
}
const USE_DURATION:i32=72_000;
const HOLD_TICKS:i32=8;
#[derive(Clone)]
struct Press { slot:u32, original:ItemStack, dim:LevelRef, target:Option<BlockUse>, fired:bool }
#[derive(Clone)]
struct BlockUse { pos:[i32;3], hit:BlockHit, dim:LevelRef, tick:i64, held:ItemStack }
pub fn remember_block(state:&Mutex<State>,h:&dyn ServerHost,click:&BlockClick<'_>){
 if click.hand!=Hand::Main{return}
 let Some(stack)=click.stack.filter(|s|tool(&s.item().id(h)).is_some())else{return};
 let Some(p)=h.player(click.player)else{return};
 let Some(dim)=p.level(h)else{return};
 let Some(tick)=dim.game_time(h)else{return};
 memo(state).clicked.insert(p.uuid(),BlockUse{pos:click.pos,hit:click.hit,dim,tick,held:stack.clone()});
}
fn acting(h:&dyn ServerHost,seen:Option<i32>)->Option<PlayerRef>{
 let p=h.players().acting_player()?;
 if seen.is_some_and(|id|u32::try_from(id).ok()!=Some(p.entity().id())){return None}
 Some(p)
}
pub fn start_use(state:&Mutex<State>,side:HostSide<'_>,e:&LivingEntityUseItemStartEvent<'_>)->Flow{
 let host:&dyn Host=match &side{HostSide::Server(h)=>*h,HostSide::Client(h)=>*h};
 if tool(&e.stack.item().id(host)).is_none(){return Flow::Continue}
 if e.hand!=Hand::Main{return Flow::Cancel}
 if let HostSide::Server(h)=side{
  let Some(p)=acting(h,e.entity).filter(|p|crate::table_allowed(h,*p))else{return Flow::Cancel};
  let Some((slot,original))=held(h,p).filter(|(_,s)|s==e.stack)else{return Flow::Cancel};
  let Some(dim)=p.level(h)else{return Flow::Cancel};
  // Use the actual interaction target, not the camera's center. In pixel-touch
  // mode those can be different; a tap on the sky must not use the center block.
  let now=dim.game_time(h);
  let mut state=memo(state);
  let target=state.clicked.remove(&p.uuid()).filter(|b|
      b.dim==dim&&b.held==original&&now.is_some_and(|now|now>=b.tick&&now-b.tick<=2));
  state.using.insert(p.uuid(),Press{slot,original,dim,target,fired:false});
 }
 Flow::Continue
}
fn matches_press(h:&dyn ServerHost,p:PlayerRef,press:&Press,stack:&ItemStack)->bool{
 crate::table_allowed(h,p)&&press.original==*stack&&p.level(h)==Some(press.dim)
  &&held(h,p).is_some_and(|(slot,item)|slot==press.slot&&item==press.original)
}
pub fn hold_use(state:&Mutex<State>,h:&mut dyn ServerHost,e:&LivingEntityUseItemTickEvent<'_>){
 if e.hand!=Hand::Main||e.duration>USE_DURATION-HOLD_TICKS+1{return}
 let Some(p)=acting(h,e.entity)else{return};
 let Some(press)=memo(state).using.get(&p.uuid()).filter(|r|!r.fired).cloned()else{return};
 if !matches_press(h,p,&press,e.stack){memo(state).using.remove(&p.uuid());return}
 if let Some(track)=memo(state).using.get_mut(&p.uuid()){track.fired=true;}
 use_skill(state,h,p,&press);
}
pub fn stop_use(state:&Mutex<State>,h:&mut dyn ServerHost,e:&LivingEntityUseItemStopEvent<'_>){
 if e.hand!=Hand::Main||tool(&e.stack.item().id(h)).is_none(){return}
 let Some(p)=acting(h,e.entity)else{return};
 let Some(press)=memo(state).using.remove(&p.uuid())else{return};
 if press.fired||!matches_press(h,p,&press,e.stack){return}
 if e.duration<=USE_DURATION-HOLD_TICKS{use_skill(state,h,p,&press);}
 else if press.target.is_none(){activate(h,p,"charge");}
 else if tool(&e.stack.item().id(h)).is_some_and(|t|t.modes().len()>1){activate(h,p,"mode");}
}
fn use_skill(state:&Mutex<State>,h:&mut dyn ServerHost,p:PlayerRef,press:&Press){
 let (l,item)=(press.dim,&press.original);
 let Some(t)=tool(&item.item().id(h))else{return};
 if t.kind==Kind::Sword {sweep(h,p,t,item);return}
 let ent=p.entity();
 if let Some(target)=&press.target{
  let Some(eye)=ent.eye_position(h)else{return};
  let reach=h.living(ent).and_then(|x|x.attribute_value(h,"minecraft:block_interaction_range"))
    .filter(|r|r.is_finite()).unwrap_or(4.5).clamp(0.,64.);
  let d2=(0..3).map(|i|(eye[i]-target.hit.point[i]).powi(2)).sum::<f64>();
  if !d2.is_finite()||d2>(reach+0.75).powi(2)||!l.is_loaded(h,target.pos){return}
  let Ok(id)=i32::try_from(ent.id())else{return};
  let mut use_on=UseOnEvent{stack:item,pos:target.pos,face:target.hit.face,hand:Hand::Main,
       hit:target.hit,player:p.uuid(),player_entity_id:id};
  if crate::tool_actions::on_block(state,h,&mut use_on).is_some(){return}
 }
 if t.kind==Kind::Katar && p.is_secondary_use_active(h)!=Some(true){sweep(h,p,t,item);return}
 let _=crate::tool_actions::on_air(state,h,p,item);
}
pub fn commands()->Vec<Command>{
    ["ee","ee charge","ee discharge","ee mode","ee night","ee extra","ee toggle","ee repair","ee craft","ee zap","ee nova","ee step","ee shoot","ee gem_arm","ee gem_offense","ee gem_offense on","ee gem_offense off"].iter().map(|x|Command::new(x)).collect()
}
pub fn command(h:&mut dyn ServerHost,e:&mut RunModCommandEvent<'_>)->Flow{
    let CommandSource::Player{player:p,..}=e.source else{return Flow::Cancel};let p=*p;
    let action=e.command.literals.get(1).map(String::as_str);
    if action.is_some_and(|a|gem_command(h,p,a)||crate::accessories::command(h,p,a)){return Flow::Cancel}
    if action==Some("night"){
        let Some((idx,mut helmet))=p.inventory_slots(h).and_then(|v|v.into_iter().find(|(i,s)|*i==39&&s.item().id(h)=="equivalent:gem_helmet"))else{
            tell(h,p,"请先戴上宝石头盔");return Flow::Cancel
        };
        let off=number(&helmet,crate::armor_parity::NIGHT_ON)!=0;
        let mut d=data(&helmet);d.insert(crate::armor_parity::NIGHT_ON.into(),Tag::Int(i32::from(!off)));
        if apply(&mut helmet,d)&&p.set_inventory_slot(h,idx,Some(helmet)).is_ok(){
            if off && let Some(k)=h.effect_key("minecraft:night_vision")&&let Some(l)=h.living(p.entity())
                && l.effect(h,k).is_some_and(|f|f.ambient&&!f.visible&&f.duration<=220) {
                let _=l.remove_effect(h,k);
            }
            say(h,p,if off{"宝石头盔夜视已关闭"}else{"宝石头盔夜视已打开"});
        }
        return Flow::Cancel
    }
    let Some(action@("charge"|"discharge"|"mode"|"extra"))=action else {
        tell(h,p,"手持物质工具：轻点空气充能，轻点方块切模式，长按施放。也可用 /ee charge、/ee mode、/ee extra；/ee night 切换头盔夜视。");
        return Flow::Cancel
    };
    activate(h,p,action);
    Flow::Cancel
}
pub(crate) fn activate(h:&mut dyn ServerHost,p:PlayerRef,action:&str){
    if !crate::table_allowed(h,p){return}
    let Some((idx,mut item))=held(h,p)else{return};
    let Some(t)=tool(&item.item().id(h))else{say(h,p,"请手持暗物质或红物质工具");return};
    if action=="extra"{sweep(h,p,t,&item);return}
    let mut d=data(&item);
    let c=charge(t,&item);let m=mode(t,&item);
    let next_c=match action{"charge"=>if c>=t.max(){1}else{c+1},"discharge"=>(c-1).max(0),_=>c};
    let next_m=if action=="mode"{(m+1)%t.modes().len()}else{m};
    d.insert("equivalent:charge".into(),Tag::Int(next_c));
    d.insert(mode_key(t).into(),Tag::Int(next_m as i32));
    if apply(&mut item,d)&&p.set_inventory_slot(h,idx,Some(item)).is_ok(){
        if c!=next_c{sound(h,p,if next_c>c{"equivalent:charge"}else{"equivalent:uncharge"},1.);}
        say(h,p,format!("{} · 充能 {}/{}",t.modes()[next_m],next_c,t.max()));
    }
}
