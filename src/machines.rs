use super::*;
#[derive(Clone,Copy,Debug,Eq,PartialEq)]
enum Kind { Chest, Condenser(u8), Collector(u8), Relay(u8), Furnace(u8) }
const MACHINES:[(&str,Kind);11]=[
 ("alchemical_chest",Kind::Chest),("condenser_mk1",Kind::Condenser(0)),("condenser_mk2",Kind::Condenser(1)),
 ("collector_mk1",Kind::Collector(0)),("collector_mk2",Kind::Collector(1)),("collector_mk3",Kind::Collector(2)),
 ("relay_mk1",Kind::Relay(0)),("relay_mk2",Kind::Relay(1)),("relay_mk3",Kind::Relay(2)),
 ("dm_furnace",Kind::Furnace(0)),("rm_furnace",Kind::Furnace(1))];
fn kind(id:&str)->Option<Kind>{let id=id.strip_prefix("equivalent:")?; MACHINES.iter().find(|(n,_)|n==&id).map(|(_,k)|*k)}
const OFFSETS:[[i32;3];6]=[[0,-1,0],[0,1,0],[0,0,-1],[0,0,1],[-1,0,0],[1,0,0]];
fn adjacent(p:[i32;3],n:usize)->[i32;3]{std::array::from_fn(|i|p[i]+OFFSETS[n][i])}
impl Kind {
 fn ports(self)->(usize,usize,usize) {
  match self {
   Self::Chest=>(0,104,0), Self::Condenser(0)=>(0,91,0), Self::Condenser(_)=>(0,42,42),
   Self::Collector(i)=>(1,8+4*i as usize,1), Self::Relay(i)=>(1,[7,13,21][i as usize],0),
   Self::Furnace(i)=>(1,9+4*i as usize,9+4*i as usize)
  }
 }
 fn capacity(self)->i64{match self{
  Self::Chest=>0,Self::Condenser(_)=>MAX,Self::Collector(i)=>[10_000,30_000,60_000][i as usize],
  Self::Relay(i)=>[100_000,1_000_000,10_000_000][i as usize],Self::Furnace(_)=>64,
 }}
 fn rate(self)->i64{match self{Self::Collector(i)=>[4,12,40][i as usize],Self::Relay(i)=>[64,192,640][i as usize],_=>0}}
 fn ui(self)->(&'static str,f32,f32,f32,f32) { match self {
  Self::Chest=>("alchchest",255.,230.,48.,152.),
  Self::Condenser(0)=>("condenser",255.,233.,48.,154.),Self::Condenser(_)=>("condenser_mk2",255.,233.,48.,154.),
  Self::Collector(0)=>("collector1",176.,166.,8.,84.), Self::Collector(1)=>("collector2",200.,165.,20.,84.),
  Self::Collector(_)=>("collector3",218.,165.,30.,84.),
  Self::Relay(0)=>("relay1",175.,176.,8.,95.),Self::Relay(1)=>("relay2",193.,182.,16.,101.),
  Self::Relay(_)=>("relay3",212.,194.,26.,113.),
  Self::Furnace(0)=>("dmfurnace",178.,165.,8.,84.),Self::Furnace(_)=>("rmfurnace",209.,165.,24.,84.)
 }}
 fn slots(self)->Vec<Option<ScreenSlot>>{
  fn grid(x:i32,y:i32,w:i32,h:i32)->impl Iterator<Item=[f32;2]> { (0..h).flat_map(move |j|(0..w).map(move|i|[(x+i*18) as f32,(y+j*18) as f32])) }
  let p:Vec<[f32;2]>=match self {
   Self::Chest=>grid(12,5,13,8).collect(),
   Self::Condenser(0)=>grid(12,26,13,7).collect(),
   Self::Condenser(_)=>grid(12,26,6,7).chain(grid(138,26,6,7)).collect(),
   Self::Collector(i)=>{
    let x=[124,140,158][i as usize]; let m=[20,18,18][i as usize];
    std::iter::once([x as f32,58.]).chain(grid(m,8,2+i32::from(i),4).rev_collect()).chain([[x as f32,13.]]).collect()
   },
   Self::Relay(i)=>{
    let x=i as usize; let w=[2,3,4][x]; let y=[43.,44.,58.][x];
    std::iter::once([[127.,144.,164.][x],y]).chain([[[67.,84.,104.][x],y]]).chain(grid([27,26,28][x],[17,18,18][x],w,w+1).rev_collect()).collect()
   },
   Self::Furnace(i)=>{
    let x=i32::from(i)*16; let w=2+i32::from(i);
    // One central slot and two rows on each side, per the original container.
    [[(49+x) as f32,53.],[(49+x) as f32,17.]].into_iter()
     .chain(grid(13,8,w,4).rev_collect()).take(2+8+4*i as usize)
     .chain([[(109+x) as f32,35.]])
     .chain(grid(131+x,8,w,4).rev_collect()).take(19+8*i as usize).collect()
   },
  };
  p.into_iter().map(|p|Some(ScreenSlot{position:p,no_item_icon:None})).collect()
 }
}
trait ReverseGrid:Iterator+Sized{fn rev_collect(self)->std::iter::Rev<std::vec::IntoIter<Self::Item>>{self.collect::<Vec<_>>().into_iter().rev()}}
impl<I:Iterator> ReverseGrid for I{}
pub fn register(r:&mut dyn Registrar){
 for (name,k) in MACHINES {
  let id=format!("equivalent:{name}");
  let kind=r.block_entity_type(name).blocks(&[name]).build();
  r.block_entity_part(&kind,Machine).expect("ProjectE machine entity");
  let block=r.block_key(&id);
  let (a,n,m)=k.ports();
  let inputs:Vec<usize>=match k{Kind::Collector(_)=>(0..a+n).collect(),Kind::Relay(_)=>(1..a+n).collect(),_=>(a..a+n).collect()};
  let outputs:Vec<usize>=match k{Kind::Chest|Kind::Condenser(0)=>(a..a+n).collect(),Kind::Relay(_)=>vec![0],_=>(a+n..a+n+m).collect()};
  let mut sides=std::array::from_fn(|i|if i==0 {outputs.clone()} else {inputs.clone()});
  if matches!(k,Kind::Furnace(_)){for i in 2..6{sides[i]=vec![0];}}
  let mut inputs=inputs;
  if matches!(k,Kind::Furnace(_)){inputs.push(0);}
  r.block_container(&block,ModContainer{slots:a+n+m,faces:sides,inputs,outputs,menu:Some(id.clone()),facing:None});
  if matches!(k,Kind::Chest){r.block_entity_part_on_block(block,Lid);}
  if matches!(k,Kind::Furnace(_)|Kind::Collector(_)|Kind::Relay(_)){r.menu_part(&id,MachineRules);}
 }
}
struct MachineRules;
#[mod_api::horizon_part]
impl MenuPart for MachineRules {
 fn menu_slot_rules(&self,h:&dyn Host,e:&mut MenuSlotRulesEvent<'_>){
  if !e.may_place{return}
  let Some(k)=kind(e.menu)else{return};
  if e.slot>=k.slots().len(){return}
  let id=e.stack.item().id(h);
  match k{
   Kind::Collector(_)=>{e.may_place=e.slot==0&&gear::star(&id) || fuel_next(&id).is_some();}
   Kind::Relay(_)=>{e.may_place=if e.slot==0{gear::star(&id)}else{gear::star(&id)||value(e.stack,h).is_some()};}
   Kind::Furnace(_) if e.slot==0=>{e.may_place=gear::star(&id)||fuel_ticks(&id)>0;}
   _=>{}
  }
 }
}
fn int(n:&Compound,k:&str)->i64{match n.get(&k.into()){Some(Tag::Int(x))=>i64::from(*x),Some(Tag::Long(x))=>*x,_=>0}}
fn strval(n:&Compound,k:&str)->String{match n.get(&k.into()){Some(Tag::String(x))=>x.to_string_lossy(),_=>String::new()}}
fn set(n:&mut Compound,k:&str,v:i64){n.insert(k.into(),Tag::Long(v));}
fn energy(n:&Compound,k:Kind)->i64{int(n,"eq_emc").clamp(0,k.capacity())}
fn value(s:&ItemStack,h:&dyn Host)->Option<i64>{
 if !plain(s)||has_cargo(s)||bags::lookup(h,s){return None}let id=s.item().id(h); emc(&id).map(|r|r.2)
}
const FUELS:[(&str,i64);15]=[
 ("minecraft:charcoal",32),("minecraft:redstone",64),("minecraft:redstone_block",576),("minecraft:coal",128),
 ("minecraft:coal_block",1152),("minecraft:gunpowder",192),("minecraft:glowstone_dust",384),("minecraft:blaze_powder",768),
 ("minecraft:glowstone",1536),("equivalent:alchemical_coal",512),("equivalent:alchemical_coal_block",4608),
 ("equivalent:mobius_fuel",2048),("equivalent:mobius_fuel_block",18432),("equivalent:aeternalis_fuel",8192),("equivalent:aeternalis_fuel_block",73728)];
fn fuel_value(id:&str)->Option<i64>{FUELS.iter().find(|x|x.0==id).map(|x|x.1)}
fn xp_button(k:Kind)->Option<[f32;2]>{match k{Kind::Furnace(i)=>Some([72.+f32::from(i)*16.,55.]),_=>None}}
const XP_SCALE:i64=1_000;
fn unlock_pos(k:Kind)->Option<[f32;2]>{match k{Kind::Condenser(_)=>Some([12.,6.]),Kind::Collector(i)=>Some([[153.,169.,187.][i as usize],36.]),_=>None}}
fn fuel_next(id:&str)->Option<(&'static str,i64)>{
 // Increasing EMC order from the original collector fuel tag, never converts back down.
 let a=FUELS.iter().find(|x|x.0==id)?;
 let b=FUELS.iter().filter(|x|x.1>a.1).min_by_key(|x|x.1)?;
 Some((b.0,b.1-a.1))
}
fn fuel_ticks(id:&str)->i64 {
 match id {
  "equivalent:alchemical_coal"=>6400,"equivalent:mobius_fuel"=>25600,"equivalent:aeternalis_fuel"=>102400,
  "equivalent:alchemical_coal_block"=>57600,"equivalent:mobius_fuel_block"=>230400,"equivalent:aeternalis_fuel_block"=>921600,
  "minecraft:coal"|"minecraft:charcoal"=>1600,"minecraft:coal_block"=>16000,"minecraft:blaze_rod"=>2400,
  "minecraft:lava_bucket"=>20000,"minecraft:dried_kelp_block"=>4000,"minecraft:bamboo"=>50,"minecraft:stick"=>100,
  x if x.starts_with("minecraft:")&&!x.contains("crimson")&&!x.contains("warped")&&x.ends_with("_slab")&&["oak","birch","spruce","jungle","acacia","mangrove","cherry","pale_oak","bamboo"].iter().any(|p|x.trim_start_matches("minecraft:").starts_with(p))=>150,
  x if x.starts_with("minecraft:")&&!x.contains("crimson")&&!x.contains("warped")&&["_planks","_log","_wood","_stairs","_fence"].iter().any(|p|x.ends_with(p))=>300,
  _=>0
 }
}
fn insert(h:&dyn Host,dst:&mut [Option<ItemStack>],item:&ItemStack)->bool{
 let Some(max)=h.max_stack_size(item.item())else{return false};
 let mut left=item.count();
 let mut edits=Vec::new();
 for (i,s) in dst.iter().enumerate(){
  if let Some(s)=s && !s.is_stackable_with(item){continue}
  let count=s.as_ref().map_or(0,ItemStack::count);
  let n=left.min(max.saturating_sub(count));if n==0{continue}
  let mut t=s.as_ref().unwrap_or(item).clone();
  if t.set_count(count+n).is_err(){return false}
  edits.push((i,t));left-=n;if left==0{break}
 }
 if left!=0{return false}
 for (i,s) in edits{dst[i]=Some(s);}true
}
fn energy_in_star(h:&dyn Host,s:&mut ItemStack,emc:&mut i64,max:i64,rate:i64,drain:bool)->bool{
 let Some(cap)=gear::star_cap(&s.item().id(h)) else{return false};
 let current=gear::stored(s).clamp(0,cap);
 let n=if drain{current.min(max.saturating_sub(*emc)).min(rate)}else{(cap-current).min(*emc).min(rate)};
 if n<=0{return false}
 let mut data=gear::data(s);
 let k="equivalent:stored_emc".into();
 let next=if drain{current-n}else{current+n};
 if next==0{data.remove(&k);}else{data.insert(k,Tag::Long(next));}
 let written=if data.is_empty(){
  let mut patch=s.components().map(Compound::from).unwrap_or_default();
  patch.remove(&"minecraft:custom_data".into());s.set_components(patch).is_ok()
 }else{gear::apply(s,data)};
 if !written{return false}
 if drain{*emc+=n}else{*emc-=n}true
}
type Pending=(String,[i32;3]);
static PENDING:OnceLock<Mutex<Vec<Pending>>>=OnceLock::new();
fn pending()->&'static Mutex<Vec<Pending>>{PENDING.get_or_init(Mutex::default)}
pub fn flush(h:&mut dyn ServerHost){
 let moves=if let Ok(mut q)=pending().lock(){std::mem::take(&mut*q)}else{return};
 for (dim,pos) in moves{
  let Some(l)=h.level(&dim)else{continue};
  let Some(sender)=h.block_entity(l,pos)else{continue};
  let Some(k)=l.block_state(h,pos).and_then(|b|kind(&b.block().id(h)))else{continue};
  for d in 0..6 {
   let q=adjacent(pos,d);
   let Some(t)=l.block_state(h,q).and_then(|b|kind(&b.block().id(h)))else{continue};
   if !matches!(t,Kind::Condenser(_)|Kind::Furnace(_)) && !(matches!(k,Kind::Collector(_))&&matches!(t,Kind::Relay(_))){continue}
   let Some(receiver)=h.block_entity(l,q)else{continue};
   let result=h.transaction(|h,_|{
    let a=sender.data(h).ok_or(())?;
    let b=receiver.data(h).ok_or(())?;
    if matches!(t,Kind::Condenser(_))&&emc(&strval(&b,"eq_target")).is_none(){return Ok(false)}
    let old=energy(&a,k);let cur=energy(&b,t);
    let limit=if matches!(t,Kind::Furnace(_)){2}else{k.rate()};
    let n=old.min(limit).min(t.capacity()-cur);if n==0{return Ok(false)}
    let mut a=Compound::default();let mut b=Compound::default();
    set(&mut a,"eq_emc",old-n);set(&mut b,"eq_emc",cur+n);
    if !receiver.merge_data(h,b).map_err(|_|())? {return Err(())}
    if !sender.merge_data(h,a).map_err(|_|())? {return Err(())}
    Ok(true)
   });
   if result==Ok(true){break}
  }
 }
}
pub fn click(h:&mut dyn ServerHost,click:&BlockClick<'_>,p:PlayerRef)->bool{
 if !allowed(h,p)||!matches!(click.hand,Hand::Main){return false}
 let Some(l)=p.level(h)else{return false};
 let Some(k)=l.block_state(h,click.pos).and_then(|b|kind(&b.block().id(h)))else{return false};
 let Some(ent)=h.block_entity(l,click.pos)else{return false};
 if p.entity().is_shift_key_down(h)!=Some(true){
  let opened=p.open_menu(h,ent).ok()==Some(true);
  // The engine gives a mod chest no lid and a mod container no sound of its own, so
  // `chest` keeps the chest's `open` state and plays both sounds; see it. The
  // engine's own `player_container_open` hook hears the same open and is deduped.
  if opened && let Some(dim)=p.dimension(h){chest::opened(h,p.uuid(),&dim.to_string(),click.pos,matches!(k,Kind::Chest));}
  return opened
 }
 if !matches!(k,Kind::Condenser(_)){return false}
 let target=if let Some(s)=click.stack{
  let id=s.item().id(h);
  if emc(&id).is_none()||!plain(s){say(h,p,"手持有 EMC 的普通物品来设置目标");return true}
  id
 }else{String::new()};
 let mut patch=Compound::default();patch.insert("eq_target".into(),string(&target));
 if ent.merge_data(h,patch).is_ok(){
  let label=emc(&target).map(|r|r.1).unwrap_or("无");
  say(h,p,format!("聚集器目标：{label}"));
 }
 true
}

/// The alchemical chest's lid, attached to the *block*: the hooks that ask by
/// block (`block_entity_client_ticks`, `block_entity_submit`) only ever find a
/// part attached with `block_entity_part_on_block`, never one on the type.
struct Lid;
#[mod_api::horizon_part]
impl BlockPart for Lid {}
#[mod_api::horizon_part]
impl BlockEntityPart for Lid{
 fn block_entity_client_ticks(&self,_:&dyn ClientHost,e:&mut BlockEntityClientTicksEvent<'_>){e.ticks=true;}
 fn block_entity_submit(&self,h:&dyn ClientHost,e:&mut BlockEntitySubmitEvent<'_>){chest::submit(h,e);}
}

/// Whether `id` is one of this mod's container machines.
pub fn is_machine(id:&str)->bool{kind(id).is_some()}
/// Whether `id` is the alchemical chest, the one machine whose lid this mod draws.
pub fn is_chest(id:&str)->bool{matches!(kind(id),Some(Kind::Chest))}

struct Machine;
#[mod_api::horizon_part]
impl BlockPart for Machine {}
#[mod_api::horizon_part]
impl BlockEntityPart for Machine{
 fn block_entity_ticks(&self,_:&dyn Host,e:&mut BlockEntityTicksEvent<'_>){e.ticks|=kind(e.block).is_some();}
 fn block_entity_client_tick(&self,h:&mut dyn ClientHost,e:&mut BlockEntityClientTickEvent<'_>){
  if !matches!(kind(e.entity.id()),Some(Kind::Chest)){return}
  let states=h.block_states();
  let open=chest::is_open(e.state.property(&states,"open").ok().flatten(),&e.entity.nbt);
  chest::client_tick(e.pos,open);
 }
 fn screen(&self,_:&dyn Host,e:&mut ScreenEvent<'_>)->Option<Screen>{
  let k=kind(e.block)?;let (_,width,height,inventory_x,inventory_y)=k.ui();
  Some(Screen{width,height,slots:k.slots(),inventory_x,inventory_y,own_background:true,own_labels:true,..Default::default()})
 }
 fn screen_draw(&self,h:&dyn ClientHost,e:&mut ScreenDrawEvent<'_>){
  let Some(k)=kind(e.block)else{return};let (tex,w,ht,ix,iy)=k.ui();let [x,y]=e.origin;
  e.draw.sprite(&format!("equivalent:gui/{tex}"),[0.,0.,w,ht],[x,y,w,ht],None);
  e.draw.text("物品栏",[x+ix,y+iy-10.],0xff404040,false);
  let display=(0..4).rev().fold(0u64,|a,i|(a<<15)|e.data.get(i).copied().unwrap_or(0).clamp(0,32767) as u64);
  match k{
   Kind::Condenser(_)=>{
    e.draw.text(&format!("{display} EMC"),[x+34.,y+8.],0xff404040,false);
    if let Some(row)=e.data.get(4).and_then(|n|emc_at(n.saturating_sub(1) as usize)) {
     if *e.data.get(4).unwrap_or(&0)>0 && let Some(item)=stack(h,row.0,1){e.draw.item(item.item(),[x+12.,y+6.],16.);}
    }
    e.draw.text("拿起物品点左上角设目标；空手点清除",[x+12.,y+144.],0xff404040,false);
   },
   Kind::Collector(i)=>{
    e.draw.text(&format!("{display} EMC"),[x+w-104.,y+3.],0xff404040,false);
    if let Some(idx)=e.data.get(4).filter(|n|**n>0)&&let Some((id,_))=FUELS.get((*idx-1) as usize)&&let Some(s)=stack(h,id,1){
     e.draw.item(s.item(),[x+[153.,169.,187.][i as usize],y+36.],16.);
    }
   }
   Kind::Relay(_)=>{e.draw.text(&format!("{display} EMC"),[x+w-104.,y+3.],0xff404040,false);}
   Kind::Furnace(i)=>{
    let o=f32::from(i)*16.;let n=e.data.get(5).copied().unwrap_or(0).clamp(0,24) as f32;
    if n>0.{e.draw.fill([x+72.+o,y+41.,n,4.],0xffcd852b);}
    if e.data.get(6).copied().unwrap_or(0)>0{e.draw.fill([x+49.+o,y+35.,13.,10.],0xffdc8b28);}
    if let Some([a,b])=xp_button(k){
      e.draw.fill([x+a,y+b,29.,13.],0xff303030);
      e.draw.text(&format!("经验 {}",e.data.get(4).copied().unwrap_or(0)),[x+a+1.,y+b+2.],0xffe3ff9e,false);
    }
   }
   _=>{}
  }
 }
 fn screen_click(&self,_:&dyn ClientHost,e:&mut ScreenClickEvent<'_>)->Option<i32>{
  let k=kind(e.block)?;
  let [mx,my]=e.at;
  if let Some([x,y])=xp_button(k){return (mx>=x&&mx<x+29.&&my>=y&&my<y+13.).then_some(908)}
  let [x,y]=unlock_pos(k)?;
  (mx>=x-1.&&mx<x+17.&&my>=y-1.&&my<y+17.).then_some(907)
 }
 fn menu_button(&self,h:&mut dyn ServerHost,e:&mut MenuButtonEvent<'_>){
  let Some(p)=h.player(e.context.player).filter(|p|allowed(h,*p))else{return};
  if e.context.id==908&&matches!(kind(e.entity.id()),Some(Kind::Furnace(_))){
   let value=int(&e.entity.nbt,"eq_xp").max(0);
   let points=(value/XP_SCALE).min(20_000);
   if points>0&&p.give_experience_points(h,points as u32){
    set(&mut e.entity.nbt,"eq_xp",value-points*XP_SCALE);
    if let Some(slot)=e.entity.data.get_mut(4){*slot=((value-points*XP_SCALE)/XP_SCALE).min(32_767) as i32;}
    say(h,p,format!("已领取 {points} 点熔炼经验"));
   }
   return
  }
  if e.context.id!=907{return}
  let Some(k)=kind(e.entity.id()).filter(|x|unlock_pos(*x).is_some())else{return};
  let id=if let Some(c)=e.carried.as_ref(){
   let id=c.item().id(h);
   if !plain(c)||match k{Kind::Condenser(_)=>emc(&id).is_none(),Kind::Collector(_)=>fuel_value(&id).is_none(),_=>true}{
    say(h,p,"这个物品不能设为目标");return
   }
   id
  }else{String::new()};
  e.entity.nbt.insert("eq_target".into(),string(&id));
 }
 fn block_entity_tick(&self,h:&mut dyn ServerHost,e:&mut BlockEntityTickEvent<'_>){
  *e.reply=BlockEntityTickReply::Unchanged;
  let Some(k)=kind(e.entity.id())else{return};
  let dim=h.dimension().to_string();let Some(l)=h.level(&dim)else{return};
  // A chest has no machine work: it only keeps its lid honest when a saved world
  // left it up (see `chest::repair`), before the item check below.
  if matches!(k,Kind::Chest){chest::repair(h,l,&dim,e.pos);return}
  let (a,n,m)=k.ports();if e.entity.items.len()!=a+n+m{return}
  let mut balance=energy(&e.entity.nbt,k);
  let mut next=e.entity.nbt.clone();
  let mut items=e.entity.items.clone();
  let tick=l.game_time(h).unwrap_or(0);
  let target=strval(&next,"eq_target");
  let mut progress=0i32;let mut lit=false;
  let cycles=crate::pedestal::speed(&dim,l,e.pos,tick);
  for cycle in 0..cycles {
  lit=false;
  match k{
   Kind::Chest=>return,
   Kind::Collector(_)=>{
    let above=adjacent(e.pos,1);
    let block_light=l.brightness(h,LightLayer::Block,above).unwrap_or(0);
    let sky=l.brightness(h,LightLayer::Sky,above).unwrap_or(0);
    let sun=if matches!(l.day_time(h).unwrap_or(0).rem_euclid(24000),0..=12500|23500..=23999){sky}else{sky.saturating_sub(11)};
    let lv=if dim=="minecraft:the_nether"{16}else{1+block_light.max(sun).clamp(0,15)};
    let sub=int(&next,"eq_fraction").clamp(0,319)+k.rate()*i64::from(lv);
    balance=(balance+sub/320).min(k.capacity());set(&mut next,"eq_fraction",sub%320);
    if let Some(s)=items[0].as_mut(){energy_in_star(h,s,&mut balance,k.capacity(),k.rate(),false);}
    for i in 0..a+n {
     let Some(s)=items[i].as_ref()else{continue};if !plain(s){continue}
     let sid=s.item().id(h);
     let upgrade=if target.is_empty(){fuel_next(&sid)}
          else{fuel_value(&sid).zip(FUELS.iter().find(|(id,_)|*id==target)).and_then(|(origin,(item,price))|(*price>origin).then_some((*item,*price-origin)))};
     let Some((to,cost))=upgrade else{continue};
     if cost<=balance && let Some(out)=stack(h,to,1) && insert(h,&mut items[a+n..],&out){
      items[i]=items[i].as_ref().and_then(|s|s.clone().shrink(1));balance-=cost;
     }
     break;
    }
   },
   Kind::Relay(_)=>{
    if let Some(s)=items[0].as_mut(){energy_in_star(h,s,&mut balance,k.capacity(),k.rate(),false);}
    for slot in &mut items[1..]{
     let Some(s)=slot.as_mut()else{continue};
     if energy_in_star(h,s,&mut balance,k.capacity(),k.rate(),true){break}
     if let Some(v)=value(s,h) && balance+v<=k.capacity(){balance+=v;*slot=s.clone().shrink(1);break}
    }
   },
   Kind::Condenser(i)=>{
    if let Some(row)=emc(&target) {
     let out=if i==0 {0}else{n};
     if balance<row.2 {
      for s in &mut items[..n]{
       let Some(item)=s.as_ref()else{continue};
       if item.item().id(h)==row.0{continue}
       if let Some(v)=value(item,h) && balance+v<=k.capacity(){balance+=v;*s=item.clone().shrink(1);break}
      }
     }
     for _ in 0..(1+3*i){
      if balance<row.2{break}
      let Some(s)=stack(h,row.0,1)else{break};
      if !insert(h,&mut items[out..],&s){break} balance-=row.2;
     }
    }
   },
   Kind::Furnace(i)=>{
    let mut burn=int(&next,"eq_burn").saturating_sub(1).max(0);
    let mut elapsed=int(&next,"eq_cook").clamp(0,10);
    let current=strval(&next,"eq_cooking");
    let cook=if i==0{10}else{3};
    let rt=Identifier::parse("minecraft:smelting").unwrap();
    let smelt=(a..a+n).filter_map(|j|{
      let input=items[j].clone()?;
      let r=l.recipe_for(h,&rt,&RecipeInput::Single(preview(&input))).ok().flatten()?;
      let id=input.item().id(h);
      let mut output=r.output.clone();
      let ore=id.starts_with("minecraft:")&&(id.ends_with("_ore")||matches!(id.as_str(),"minecraft:raw_iron"|"minecraft:raw_gold"|"minecraft:raw_copper"));
      // A bounded deterministic ore bonus, shared by normal and accelerated ticks.
      let roll=((tick.saturating_add(i64::from(cycle)) as u64).wrapping_mul(0x9e3779b97f4a7c15)^(e.pos[0] as u64).wrapping_mul(0xe220a8397b1dcdaf)^(e.pos[2] as u64).wrapping_mul(0xa0761d6478bd642f))>>57;
      if ore && roll<match(i,id.contains(":raw_")){(0,false)=>64,(0,true)=>43,(_,false)=>128,(_,true)=>85}{let _=output.set_count(output.count().saturating_mul(2));}
      let mut outputs=items[a+n..].to_vec();
      if !insert(h,&mut outputs,&output)||r.remainders.first().and_then(Option::as_ref).is_some_and(|rem|!insert(h,&mut outputs,rem)){return None}
      Some((j,input,id,r.experience,outputs))
    }).next();
    if let Some((slot,input,id,experience,outputs))=smelt{
      if current!=id {elapsed=0;next.insert("eq_cooking".into(),string(&id));}
      if burn==0&&balance<2 && let Some(f)=items[0].as_mut(){
       energy_in_star(h,f,&mut balance,k.capacity(),2,true);
       if balance<2 {
        let fid=f.item().id(h);let fuel=fuel_ticks(&fid);
        if fuel>0{
         if fid=="minecraft:lava_bucket"{if f.count()==1{items[0]=stack(h,"minecraft:bucket",1);burn=fuel*i64::from(3+i);}}
         else{items[0]=f.clone().shrink(1);burn=fuel*i64::from(3+i);}
        }
       }
      }
      if burn>0||balance>=2{
       if burn==0{balance-=2;}
       lit=true;elapsed+=1;
       if elapsed>=cook{
        items[a+n..].clone_from_slice(&outputs);items[slot]=input.shrink(1);elapsed=0;
        let add=(experience.max(0.).min(1000.)*XP_SCALE as f32).round() as i64;
        let xp=int(&next,"eq_xp").max(0).saturating_add(add).min(32_767*XP_SCALE);
        set(&mut next,"eq_xp",xp);
       }
      }else{elapsed=elapsed.saturating_sub(1)}
    }
    set(&mut next,"eq_burn",burn);set(&mut next,"eq_cook",elapsed);progress=(elapsed*24/cook) as i32;
   }
  }
  } // Extra cycles run this machine’s own state, not another mod’s tick callback.
  if k.rate()>0 && balance>0 && tick.rem_euclid(4)==0 && let Ok(mut q)=pending().lock() && q.len()<256{q.push((dim,e.pos));}
  set(&mut next,"eq_emc",balance);
  let stat=match k{
   Kind::Condenser(_)=>emc_index(&target).map_or(0,|i|1+i as i32),
   Kind::Collector(_)=>FUELS.iter().position(|x|x.0==target).map_or(0,|i|1+i as i32),
   Kind::Furnace(_)=>(int(&next,"eq_xp")/XP_SCALE).clamp(0,32_767) as i32,
   _=>0
  };
  let mut data:Vec<i32>=(0..4).map(|i|((balance>>(15*i))&32767) as i32).collect();
  data.extend([stat,progress,i32::from(lit)]);
  if next!=e.entity.nbt||items!=e.entity.items||data!=e.entity.data{
   e.entity.nbt=next;e.entity.items=items;e.entity.data=data;*e.reply=BlockEntityTickReply::Changed;
  }
 }
}
