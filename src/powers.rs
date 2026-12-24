use super::*;
const MODE:&str="equivalent:power_mode";
const CHARGE:&str="equivalent:power_charge";
const EYE:&str="equivalent:mercurial_eye";
const EYE_NAMES:[&str;6]=["创造","延伸","经典延伸","转换","经典转换","立柱"];
const ENERGY:&str="equivalent:density_emc";
const ACTIVE:&str="equivalent:active";
pub const TOGGLED:&[&str]=&["black_hole_band","harvest_goddess_band","zero_ring","gem_of_eternal_density","void_ring","arcana_ring","ignition_ring"];
const DENSITY_TARGETS:[&str;5]=["minecraft:iron_ingot","minecraft:gold_ingot","minecraft:diamond","equivalent:dark_matter","equivalent:red_matter"];
fn row(id:&str)->Option<i64>{emc(id).map(|r|r.2)}
fn id(h:&dyn Host,a:&ItemStack)->String{a.item().id(h)}
pub fn accepts(n:&str)->bool{TOGGLED.contains(&n)||matches!(n,"watch_of_flowing_time"|"archangel_smite"|"swiftwolf_rending_gale"|"destruction_catalyst"|"catalytic_lens"|"hyperkinetic_lens"|"philosophers_stone"|"mercurial_eye")}
fn set(h:&mut dyn ServerHost,p:PlayerRef,i:u32,s:ItemStack,path:&str,n:i64)->bool{crate::accessories::set_flag(h,p,i,s,path,n)}
fn mode(s:&ItemStack,max:i64)->i64{gear::number(s,MODE).clamp(0,max-1)}
fn recharge(h:&mut dyn ServerHost,p:PlayerRef,i:u32,s:ItemStack,amount:i64)->bool{h.transaction(|h,_|crate::accessories::spend(h,p,i,s,amount)).is_ok()}
pub fn cmd(h:&mut dyn ServerHost,p:PlayerRef,i:u32,s:ItemStack,n:&str,verb:&str)->bool{
 if !allowed(h,p)||!accepts(n){return false}
 let cap=match n{"watch_of_flowing_time"|"philosophers_stone"|"mercurial_eye"|"zero_ring"=>4,"destruction_catalyst"|"catalytic_lens"|"hyperkinetic_lens"=>4,_=>0};
 if matches!(verb,"charge"|"discharge")&&cap>0{
  let v=(gear::number(&s,CHARGE)+if verb=="charge"{1}else{-1}).clamp(0,cap);
  if set(h,p,i,s,CHARGE,v){say(h,p,format!("充能 {v} / {cap}"));}return true
 }
 if n=="mercurial_eye"&&verb=="mode" {
  let m=(mode(&s,6)+1)%6;
  if set(h,p,i,s,MODE,m){say(h,p,format!("墨丘利之眼：{}",EYE_NAMES[m as usize]));}
  return true
 }
 if n=="swiftwolf_rending_gale" {
   if verb=="shoot" || verb=="extra" {return crate::bolts::ring_cast(h,p,&s,crate::bolts::RingBolt::Wind)}
   if matches!(verb,"use"|"toggle"|"mode") {
     let v=1-i64::from(gear::number(&s,ACTIVE)!=0);
     if set(h,p,i,s,ACTIVE,v){say(h,p,if v==0{"疾风戒指：排斥关闭"}else{"疾风戒指：排斥开启"});}
     return true
   }
 }
 if n=="archangel_smite"&&matches!(verb,"mode"|"toggle") {
  let v=1-mode(&s,2);
  if set(h,p,i,s,MODE,v){say(h,p,if v==0{"天使之惩戒：手动"}else{"天使之惩戒：自动射击"});}
  return true
 }
 if n=="zero_ring"&&verb=="use" {
  if let (Some(l),Some(pos))=(p.level(h),p.entity().position(h)){
   freeze(h,l,p,&s,pos,3+gear::number(&s,CHARGE).clamp(0,4) as i32,true,None);
  }
  return true
 }
 if n=="void_ring"&&verb=="extra"{return blink(h,p,&s)}
 if n=="ignition_ring"&&matches!(verb,"shoot"|"extra"){return crate::bolts::ring_cast(h,p,&s,crate::bolts::RingBolt::Fire)}
 if n=="arcana_ring"&&verb=="shoot" {
  return match mode(&s,4){
    0=>crate::bolts::ring_cast(h,p,&s,crate::bolts::RingBolt::Snow),
    1=>crate::bolts::ring_cast(h,p,&s,crate::bolts::RingBolt::Fire),
    3=>crate::bolts::ring_cast(h,p,&s,crate::bolts::RingBolt::Wind),
    _=>true,
  }
 }
 if n=="arcana_ring"&&verb=="extra" {
  if mode(&s,4)==1&&let (Some(l),Some(pos),Some(dir))=(p.level(h),p.entity().position(h),p.entity().view_vector(h)){
    let (x,z)=if dir[0].abs()>dir[2].abs(){(30,3)}else{(3,30)};
    let c=pos.map(|v|v.floor() as i32);let full=id(h,&s);
    if p.item_cooldown_percent(h,&full).unwrap_or(0.)<=0.{
      for dx in -x..=x {for dy in -5..=5 {for dz in -z..=z{
        fire_at(h,l,p,&s,[c[0]+dx,c[1]+dy,c[2]+dz]);
      }}}
      let _=p.set_item_cooldown(h,&full,10);
    }
  }
  return true
 }
 if n=="black_hole_band"&&verb=="use"&&drain_aimed_source(h,p,&s){return true}
 if matches!(n,"gem_of_eternal_density"|"void_ring")&&verb=="use" {
  if p.entity().is_shift_key_down(h)!=Some(true){return false}
  if gear::number(&s,ACTIVE)>0{density_disable(h,p,i,s);}
  else if set(h,p,i,s,ACTIVE,1){say(h,p,"压缩已启用");}
  return true
 }
 if matches!(n,"gem_of_eternal_density"|"void_ring")&&verb=="toggle"&&gear::number(&s,ACTIVE)>0{
  density_disable(h,p,i,s);return true
 }
 if verb=="mode"||verb=="use"{
  if n=="watch_of_flowing_time"{
   if p.permission_level(h).unwrap_or(0)<2{say(h,p,"怀表要由存档主机或管理员使用");return true}
   let v=(mode(&s,3)+1)%3;
   if set(h,p,i,s,MODE,v){say(h,p,["时钟模式：关闭","时钟模式：快进","时钟模式：倒转"][v as usize]);}return true
  }
  if matches!(n,"gem_of_eternal_density"|"void_ring")&&verb=="mode"{
   let v=(mode(&s,5)+1)%5;
   if set(h,p,i,s,MODE,v){say(h,p,format!("压缩目标：{}",DENSITY_TARGETS[v as usize]));}
   return true
  }
  if n=="arcana_ring"&&verb=="mode" {
   let v=(mode(&s,4)+1)%4;
   if set(h,p,i,s,MODE,v){say(h,p,["奥法：冰冻","奥法：火焰","奥法：丰收","奥法：排斥"][v as usize]);}
   return true
  }
  if n=="philosophers_stone"&&verb=="mode"{
   let v=(mode(&s,3)+1)%3;if set(h,p,i,s,MODE,v){say(h,p,["贤者之石：立方","贤者之石：平面","贤者之石：直线"][v as usize]);}return true
  }
 }
 if (matches!(verb,"use"|"toggle")||verb=="mode"&&matches!(n,"ignition_ring"|"zero_ring"|"harvest_goddess_band"|"black_hole_band"))&&TOGGLED.contains(&n){
   let v=i64::from(gear::number(&s,ACTIVE)==0);
   if set(h,p,i,s,ACTIVE,v){say(h,p,if v==0{"已停止"}else{"已启用"});}
   return true
 }
 if n=="archangel_smite"&&matches!(verb,"use"|"attack"|"extra"|"shoot") {
  archangel(h,p,i,s,if verb=="use"{1}else{10});return true
 }
 false
}
pub fn nearby(h:&dyn Host,l:LevelRef,p:[f64;3],r:f64)->Vec<EntityRef>{
 l.entities_in(h,p.map(|x|x-r),p.map(|x|x+r)).unwrap_or_default()
}
fn entity_type(h:&dyn Host,e:EntityRef)->String{e.kind(h).map(|k|k.id(h)).unwrap_or_default()}
pub fn hostile(h:&dyn Host,e:EntityRef)->bool{
 let id=entity_type(h,e);id.strip_prefix("minecraft:").is_some_and(|m|matches!(m,"zombie"|"husk"|"drowned"|"zombie_villager"|"skeleton"|"stray"|"bogged"|"wither_skeleton"|"creeper"|"spider"|"cave_spider"|"phantom"|"pillager"|"vindicator"|"evoker"|"witch"|"ravager"|"blaze"|"ghast"|"hoglin"|"magma_cube"|"slime"|"guardian"|"elder_guardian"|"breeze"|"silverfish"|"endermite"|"shulker"|"warden"|"piglin_brute"|"vex"))
}
pub fn magnet(h:&mut dyn ServerHost,l:LevelRef,at:[f64;3],r:f64){
 for e in nearby(h,l,at,r).into_iter().take(32){
  if entity_type(h,e)!="minecraft:item"{continue}
  let Some(pos)=e.position(h)else{continue};
  let dir: [f64;3]=std::array::from_fn(|i|at[i]-pos[i]);
  let len=dir.iter().map(|n|n*n).sum::<f64>().sqrt();
  // Let the engine handle normal pickup delays and ownership.
  if !(1.1..=r).contains(&len){continue}
  let _=e.set_velocity(h,dir.map(|d|d*0.35/len));
 }
}
pub fn repel(h:&mut dyn ServerHost,l:LevelRef,at:[f64;3],r:f64){
 for e in nearby(h,l,at,r).into_iter().take(24){
  if !hostile(h,e){continue}
  let Some(p)=e.position(h)else{continue};let dx=p[0]-at[0];let dz=p[2]-at[2];let d=dx.hypot(dz);
  if !(0.1..=r).contains(&d){continue}
  let vy=e.velocity(h).unwrap_or([0.;3])[1].max(0.08);
  let _=e.set_velocity(h,[0.37*dx/d,vy,0.37*dz/d]);
 }
}
const HELD_INPUTS:&str="equivalent:density_inputs";
fn pending_inputs(s:&ItemStack)->BTreeMap<String,u32>{
 let d=gear::data(s);
 let Some(Tag::Compound(stash))=d.get(&HELD_INPUTS.into())else{return BTreeMap::new()};
 stash.iter().filter_map(|(key,v)|match v {
  Tag::Int(n) if *n>0&&*n<=1_000_000=>Some((key.to_string_lossy(),*n as u32)),
  _=>None,
 }).take(36).collect()
}
fn density_data(s:&mut ItemStack,pool:i64,stash:BTreeMap<String,u32>)->bool{
 let mut d=gear::data(s);
 if pool==0{d.remove(&ENERGY.into());}else{d.insert(ENERGY.into(),Tag::Long(pool));}
 if stash.is_empty(){d.remove(&HELD_INPUTS.into());}
 else{
  let mut contents=Compound::default();
  for (item,n) in stash{contents.insert(item.as_str().into(),Tag::Int(n as i32));}
  d.insert(HELD_INPUTS.into(),Tag::Compound(contents));
 }
 gear::apply(s,d)
}
fn density_disable(h:&mut dyn ServerHost,p:PlayerRef,i:u32,mut s:ItemStack){
 let old_pool=gear::number(&s,ENERGY).max(0);
 let stash=pending_inputs(&s);
 let paid:i64=stash.iter().filter_map(|(id,n)|row(id).map(|price|price.saturating_mul(i64::from(*n)))).sum();
 if paid>old_pool{say(h,p,"压缩缓存不一致，未修改物品");return}
 let done=h.transaction(|h,_|{
  if !stash.is_empty(){
   let l=p.level(h).ok_or(())?;
   let [x,y,z]=p.entity().position(h).ok_or(())?;
   let inv=p.inventory_slots(h).ok_or(())?;
   let mut slots=std::array::from_fn(|_|None);
   for (j,held) in inv{if let Some(place)=slots.get_mut(j as usize){*place=Some(held);}}
   for (id,&count) in &stash{
    let t=stack(h,id,1).ok_or(())?;let max=h.max_stack_size(t.item()).ok_or(())?.max(1);
    if let Some(plan)=plan_fill(&slots,&t,max,count){
     for (j,item) in plan{slots[j as usize]=Some(item.clone());p.set_inventory_slot(h,j,Some(item)).map_err(|_|())?;}
    }else{
     if count.div_ceil(max)>128{return Err(())}
     let mut left=count;
     while left>0{
      let n=left.min(max);let item=stack(h,id,n).ok_or(())?;
      l.spawn_item(h,x,y+0.2,z,item,40).ok().flatten().ok_or(())?;
      left-=n;
     }
    }
   }
  }
  if !density_data(&mut s,old_pool-paid,BTreeMap::new())||!set(h,p,i,s,ACTIVE,0){return Err(())}
  Ok::<(),()>(())
 });
 say(h,p,if done.is_ok(){"压缩已停止，退回未转换物品"}else{"无法退回物品，压缩设置未改动"});
}
pub fn density(h:&mut dyn ServerHost,p:PlayerRef,i:u32,mut s:ItemStack){
 let target=DENSITY_TARGETS[mode(&s,5) as usize];
 let Some(price)=row(target)else{return};
 let _=h.transaction(|h,_|{
  let mut pool=gear::number(&s,ENERGY).clamp(0,MAX);
  let mut stash=pending_inputs(&s);
  let inv=p.inventory_slots(h).ok_or(())?;
  if pool<price {
   // Original walks inventory order, extracts one or half a stack, and stores inputs until the first compression.
   if let Some((j,it,full,v))=inv.iter().find_map(|(j,it)|{
    let full=id(h,it);let v=row(&full)?;
    (v>0&&*j<36&&*j!=i&&crate::configure::permits(&s,&full)&&plain(it)&&!has_cargo(it)
     &&(h.max_stack_size(it.item()).is_some_and(|max|max>1)||crate::configure::is_whitelist(&s))&&(stash.contains_key(&full)||stash.len()<36)&&v<price).then_some((*j,it.clone(),full,v))
   }){
    let n=(it.count()/2).max(1);
    p.set_inventory_slot(h,j,it.shrink(n)).map_err(|_|())?;
    let entry=stash.entry(full).or_default();*entry=entry.checked_add(n).filter(|n|*n<=1_000_000).ok_or(())?;
    pool=pool.saturating_add(i64::from(n)*v).min(MAX);
   }else{return Ok(())}
  }
  if pool>=price {
   let good=stack(h,target,1).ok_or(())?;
   let max=h.max_stack_size(good.item()).ok_or(())?.max(1);
   let inv=p.inventory_slots(h).ok_or(())?;
   let mut slots=std::array::from_fn(|_|None);
   for (j,held) in inv {if let Some(slice)=slots.get_mut(j as usize){*slice=Some(held);}}
   let mut count=(pool/price).min(64) as u32;
   let list=loop {
    if count==0{break None}
    if let Some(writes)=plan_fill(&slots,&good,max,count){break Some(writes)}
    count/=2;
   };
   if let Some(list)=list {
    for (j,next) in list{p.set_inventory_slot(h,j,Some(next)).map_err(|_|())?;}
    pool-=price*i64::from(count);
    stash.clear();
   }
  }
  if !density_data(&mut s,pool,stash){return Err(())}
  p.set_inventory_slot(h,i,Some(s)).map_err(|_|())?;
  Ok(())
 });
}
static WATCH:OnceLock<Mutex<Option<i64>>>=OnceLock::new();
pub fn inv_tick(h:&mut dyn ServerHost,p:PlayerRef,n:i32,i:u32,item:ItemStack,id:&str,seen:&mut BTreeSet<String>){
 if !accepts(id){return}
 let Some(l)=p.level(h)else{return};let Some(pos)=p.entity().position(h)else{return};
 let active=gear::number(&item,ACTIVE)!=0;
 let c=pos.map(|x|x.floor() as i32);
 if id=="watch_of_flowing_time" && p.permission_level(h).unwrap_or(0)>=2 && mode(&item,3)!=0 {
  if l.game_rule(h,"minecraft:advance_time").ok().flatten()!=Some(GameRuleValue::Bool(true)){return}
  if p.dimension(h).is_none_or(|d|d.to_string()!="minecraft:overworld"){return}
  if let Some(now)=l.game_time(h)&&let Ok(mut last)=WATCH.get_or_init(Mutex::default).lock()&&*last!=Some(now){
   *last=Some(now);drop(last);
   let base=l.clock_time(h).unwrap_or(0);let step=40*(1+gear::number(&item,CHARGE).clamp(0,4));
   let _=l.set_clock_time(h,(if mode(&item,3)==1{base.saturating_add(step)}else{base.saturating_sub(step)}).max(0));
  }
 }
 if matches!(id,"ignition_ring"|"arcana_ring")&&let Some(living)=h.living(p.entity()) {
   gear::effect(h,living,"minecraft:fire_resistance",24);
 }
 if id=="archangel_smite"&&mode(&item,2)==1&&seen.insert(id.into()){
  archangel(h,p,i,item,1);return
 }
 if id=="ignition_ring"&&(!active||!passive_fuel(h,p,i,item.clone(),n,8)){
   if seen.insert("extinguish".into()){
    for x in -1..=1 {for y in -1..=1 {for z in -1..=1{
      let q=[c[0]+x,c[1]+y,c[2]+z];
      if l.block_state(h,q).is_some_and(|w|matches!(w.block().id(h).as_str(),"minecraft:fire"|"minecraft:soul_fire")){
       replace_checked(h,l,p,&item,q,"minecraft:air");
      }
    }}}
   }
   return
 }
 if id=="harvest_goddess_band"&&seen.insert("harvest".into()){
   let harvesting=active&&passive_fuel(h,p,i,item.clone(),n,8);
   grow_area(h,l,p,&item,c,n,harvesting);
   return
 }
 if !active||!seen.insert(id.into()){return}
 match id{
  "ignition_ring"=>ignite_area(h,l,p,&item,c,n),
  "black_hole_band"=>{if seen.insert("magnet".into()){magnet_player(h,l,p,pos,7.);}},
  "void_ring"=>{if seen.insert("magnet".into()){magnet_player(h,l,p,pos,7.);}if seen.insert("density".into()){density(h,p,i,item);}},
  "gem_of_eternal_density"=>{if seen.insert("density".into()){density(h,p,i,item);}},
  "zero_ring"=>freeze(h,l,p,&item,pos,3,true,Some(n)),
  "arcana_ring"=>match mode(&item,4){
    0=>freeze(h,l,p,&item,pos,5,true,Some(n)),
    1=>ignite_area(h,l,p,&item,c,n),
    2=>{if seen.insert("harvest".into()){grow_area(h,l,p,&item,c,n,true);}},
    3=>repel_wind(h,l,p,pos,5.),
    _=>{}
  },
  _=>{},
 }
}
// A half-second callback batches the original 0.32 EMC/tick without float drift.
pub(crate) fn passive_fuel(h:&mut dyn ServerHost,p:PlayerRef,i:u32,s:ItemStack,n:i32,fiftieths:i64)->bool{
 let rates=|t:i32|i64::from(t.max(0))*fiftieths/25;
 let cost=rates(n)-rates(n.saturating_sub(10));
 if recharge(h,p,i,s.clone(),cost){return true}
 let _=set(h,p,i,s,ACTIVE,0);false
}
fn archangel(h:&mut dyn ServerHost,p:PlayerRef,i:u32,s:ItemStack,count:usize){
 crate::bolts::arrows(h,p,i,s,count);
}
pub fn attack(h:&mut dyn ServerHost,p:PlayerRef)->bool{
 let Some((slot,item))=gear::held(h,p)else{return false};
 if id(h,&item)!="equivalent:archangel_smite"||!allowed(h,p){return false}
 archangel(h,p,slot,item,10);true
}
fn drain_aimed_source(h:&mut dyn ServerHost,p:PlayerRef,s:&ItemStack)->bool{
 let (Some(l),Some(from),Some(v))=(p.level(h),p.entity().eye_position(h),p.entity().view_vector(h))else{return false};
 let to=std::array::from_fn(|i|from[i]+5.*v[i]);
 let Some(clip)=l.clip(h,from,to,ClipBlock::Outline,ClipFluid::None)else{return false};
 let dist=if clip.miss{5.}else{clip.location.iter().zip(from).map(|(a,b)|(a-b).powi(2)).sum::<f64>().sqrt()};
 let mut seen=None;
 for i in 0..=20{
  let step=0.25*f64::from(i);
  if step>dist+0.01{break}
  let q=std::array::from_fn(|j|(from[j]+step*v[j]).floor() as i32);
  if seen.replace(q)==Some(q){continue}
  let Some((state,name))=block_at(h,l,q)else{break};
  if matches!(name.as_str(),"minecraft:water"|"minecraft:lava"|"minecraft:powder_snow")&&
      (name=="minecraft:powder_snow"||l.block_property(h,q,"level").is_none_or(|x|x=="0")){
   return replace_checked(h,l,p,s,q,"minecraft:air")
  }
  if l.block_property(h,q,"waterlogged").as_deref()==Some("true")&&p.may_build(h)==Some(true)&&within(h,l,q)&&
    p.may_use_item_at(h,q,BlockFace::Up,s)==Some(true)&&let Ok(v)=state.with(&h.block_states(),"waterlogged","false"){
    return p.place_block(h,l,q,v,true).is_ok()
  }
 }
 false
}
fn blink(h:&mut dyn ServerHost,p:PlayerRef,s:&ItemStack)->bool{
 let full=id(h,s);
 if p.item_cooldown_percent(h,&full).unwrap_or(0.)>0. {return true}
 let (Some(l),Some(from),Some(v))=(p.level(h),p.entity().eye_position(h),p.entity().view_vector(h))else{return true};
 let to=std::array::from_fn(|i|from[i]+64.*v[i]);
 let Some(hit)=l.clip(h,from,to,ClipBlock::Collider,ClipFluid::None)else{return true};
 let q=if hit.miss{std::array::from_fn(|i|(from[i]+32.*v[i]).floor() as i32)}else{hit.block};
 let is_air=|a|l.block_state(h,a).is_some_and(|state|air(&state.block().id(h)));
 // Original aims at the hit cell. Avoid embedding the player in a solid block.
 let dest=[q,[q[0],q[1]+1,q[2]],[q[0],q[1]+2,q[2]]].into_iter().find(|&a|{
  within(h,l,a)&&is_air(a)&&is_air([a[0],a[1]+1,a[2]])
 });
 if let Some([x,y,z])=dest&&p.entity().teleport_to(h,[x as f64+0.5,y as f64,z as f64+0.5],None){
  let _=p.entity().reset_fall_distance(h);
  let _=p.set_item_cooldown(h,&full,10);
 }
 true
}
fn air(id:&str)->bool{matches!(id,"minecraft:air"|"minecraft:cave_air"|"minecraft:void_air")}
pub(crate) fn within(h:&dyn Host,l:LevelRef,q:[i32;3])->bool{
 l.is_loaded(h,q)&&l.world_border(h).is_some_and(|r|q[0] as f64>=r[0]&&q[2] as f64>=r[1]&&(q[0] as f64)<r[2]&&(q[2] as f64)<r[3])
}
pub(crate) fn replace_checked(h:&mut dyn ServerHost,l:LevelRef,p:PlayerRef,s:&ItemStack,q:[i32;3],new:&str)->bool{
 if !within(h,l,q)||p.may_build(h)!=Some(true)||p.may_use_item_at(h,q,BlockFace::Up,s)!=Some(true){return false}
 standard(h,new).is_some_and(|state|p.place_block(h,l,q,state,true).is_ok())
}
pub(crate) fn fire_at(h:&mut dyn ServerHost,l:LevelRef,p:PlayerRef,s:&ItemStack,q:[i32;3])->bool{
 if !within(h,l,q)||!l.block_state(h,q).is_some_and(|state|air(&state.block().id(h))){return false}
 let below=[q[0],q[1]-1,q[2]];
 if !l.block_face_sturdy(h,below,BlockFace::Up,SupportType::Full).unwrap_or(false){return false}
 replace_checked(h,l,p,s,q,"minecraft:fire")
}
fn sample(n:i32,q:[i32;3],div:u32)->bool{
 let mut h=(n as u32).wrapping_mul(0xab19_8033);
 for x in q{h=(h^(x as u32)).wrapping_mul(0xa24b_aed5).rotate_left(11);}
 h^=h>>17;h=h.wrapping_mul(0x97fa_617d);h^=h>>15;
 h%div==0
}
fn ignite_area(h:&mut dyn ServerHost,l:LevelRef,p:PlayerRef,s:&ItemStack,c:[i32;3],n:i32){
 for x in -8..=8 {for y in -5..=5 {for z in -8..=8 {
  let q=[c[0]+x,c[1]+y,c[2]+z];
  if sample(n,q,13){fire_at(h,l,p,s,q);}
 }}}
}
fn freeze(h:&mut dyn ServerHost,l:LevelRef,p:PlayerRef,s:&ItemStack,pos:[f64;3],r:i32,snow:bool,tick:Option<i32>){
 let c=pos.map(|x|x.floor() as i32);
 let n=tick.unwrap_or_else(||l.game_time(h).unwrap_or_default() as i32);
 for x in -r..=r {for y in -r..=r {for z in -r..=r{
  let q=[c[0]+x,c[1]+y,c[2]+z];
  let up=[q[0],q[1]+1,q[2]];
  let coat=tick.is_none()||sample(n,q,13);
  let layer=snow&&sample(n,up,52);
  if !(coat||layer)||!l.is_loaded(h,q){continue}
  let Some((_,from))=block_at(h,l,q)else{continue};
  if from=="minecraft:water"{
   if coat{replace_checked(h,l,p,s,q,"minecraft:ice");}
   continue
  }
  if !snow||air(&from){continue}
  if !within(h,l,up){continue}
  let Some((up_state,name))=block_at(h,l,up)else{continue};
  if air(&name)&&coat&&l.block_face_sturdy(h,q,BlockFace::Up,SupportType::Full)==Some(true){
   replace_checked(h,l,p,s,up,"minecraft:snow");
  }else if name=="minecraft:snow"&&layer
   &&l.block_face_sturdy(h,q,BlockFace::Up,SupportType::Full)==Some(true)
   &&let Some(layer)=l.block_property(h,up,"layers").and_then(|v|v.parse::<u8>().ok()).filter(|v|*v<8)
   &&p.may_use_item_at(h,up,BlockFace::Up,s)==Some(true)&&p.may_build(h)==Some(true)
   &&let Ok(w)=up_state.with(&h.block_states(),"layers",&(layer+1).to_string()){
    let _=p.place_block(h,l,up,w,true);
  }
 }}}
}
const SEEDS:&[(&str,&str,i32)]=&[
 ("minecraft:wheat_seeds","minecraft:wheat",7),("minecraft:carrot","minecraft:carrots",7),("minecraft:potato","minecraft:potatoes",7),
 ("minecraft:beetroot_seeds","minecraft:beetroots",3),("minecraft:pumpkin_seeds","minecraft:pumpkin_stem",7),("minecraft:melon_seeds","minecraft:melon_stem",7),
 ("minecraft:nether_wart","minecraft:nether_wart",3),("minecraft:torchflower_seeds","minecraft:torchflower_crop",1),
 ("minecraft:pitcher_pod","minecraft:pitcher_crop",4)
];
fn grow_area(h:&mut dyn ServerHost,l:LevelRef,p:PlayerRef,s:&ItemStack,c:[i32;3],n:i32,harvest:bool){
 if p.may_build(h)!=Some(true){return}
 for x in -5..=5 {for y in -3..=3 {for z in -5..=5 {
  let q=[c[0]+x,c[1]+y,c[2]+z];
  if !sample(n,q,if harvest{4}else{8})||!within(h,l,q){continue}
  let Some((_,from))=block_at(h,l,q)else{continue};
  let crop=SEEDS.iter().find(|(_,b,_)|*b==from);
  let vertical=matches!(from.as_str(),"minecraft:cactus"|"minecraft:sugar_cane"|"minecraft:bamboo"|"minecraft:kelp"|"minecraft:kelp_plant");
  if crop.is_none()&&!vertical&& !from.ends_with("_sapling")&& !from.ends_with("_fungus")&&!matches!(from.as_str(),"minecraft:sweet_berry_bush"|"minecraft:cocoa"|"minecraft:pumpkin"|"minecraft:melon"){continue}
  if p.may_use_item_at(h,q,BlockFace::Up,s)!=Some(true){continue}
  let mature=crop.is_some_and(|(_,b,max)|!b.ends_with("_stem")&&l.block_property(h,q,"age").and_then(|v|v.parse::<i32>().ok())==Some(*max));
  let upper=vertical&&l.block_state(h,[q[0],q[1]-1,q[2]]).is_some_and(|b|b.block().id(h)==from);
  if harvest&&(mature||upper||matches!(from.as_str(),"minecraft:pumpkin"|"minecraft:melon")){
   if p.destroy_block(h,q,true)&&mature{replace_checked(h,l,p,s,q,&from);}
  }else{let _=l.bone_meal(h,q);}
 }}}
}
fn plant_seeds(h:&mut dyn ServerHost,l:LevelRef,p:PlayerRef,s:&ItemStack,c:[i32;3])->bool{
 let mut planted=false;
 let creative=p.game_mode(h)==Some(GameMode::Creative);
 let mut seeds=p.inventory_slots(h).unwrap_or_default().into_iter().filter(|(j,s)|*j<36&&plain(s)).filter_map(|(j,s)|{
  let full=s.item().id(h);
  let (seed,crop,_)=SEEDS.iter().find(|(a,_,_)|*a==full)?;
  Some((j,Some(s),*crop,*seed=="minecraft:nether_wart"))
 }).collect::<Vec<_>>();
 if seeds.is_empty(){return false}
 for x in -8..=8 {for z in -8..=8 {
   let soil=[c[0]+x,c[1],c[2]+z];let q=[soil[0],soil[1]+1,soil[2]];
   let Some((_,base))=block_at(h,l,soil)else{continue};
   if !matches!(base.as_str(),"minecraft:farmland"|"minecraft:soul_sand")||!l.block_state(h,q).is_some_and(|b|air(&b.block().id(h))){continue}
   let Some((slot,remaining,crop,_))=seeds.iter_mut().find(|(_,left,_,nether)|left.is_some()&&*nether==(base=="minecraft:soul_sand"))else{continue};
   let after=remaining.as_ref().unwrap().clone().shrink(1);
   let did=h.transaction(|h,_|{
    if !replace_checked(h,l,p,s,q,crop){return Err(())}
    if !creative{p.set_inventory_slot(h,*slot,after.clone()).map_err(|_|())?;}
    Ok(())
   }).is_ok();
   if did&&!creative{*remaining=after;}
   planted|=did;
 }}
 planted
}
fn block_at(h:&dyn Host,l:LevelRef,at:[i32;3])->Option<(BlockState,String)> {
 let st=l.block_state(h,at)?;Some((st,st.block().id(h)))
}
fn standard(h:&dyn Host,id:&str)->Option<BlockState>{h.block_key(id).and_then(|k|h.block_state_default(k))}
pub fn eye_buildable(id:&str)->bool{
 if let Some(id)=id.strip_prefix("minecraft:"){
  matches!(id,"stone"|"cobblestone"|"deepslate"|"cobbled_deepslate"|"bricks"|"stone_bricks"|"glass"|
   "quartz_block"|"obsidian"|"blackstone"|"dirt"|"sandstone"|"red_sandstone"|"granite"|"andesite"|"diorite"|"tuff"|"calcite") ||
   ["_planks","_terracotta","_concrete","_wool","_stained_glass","_bricks"].iter().any(|s|id.ends_with(s))
 }else{matches!(id,"equivalent:dark_matter_block"|"equivalent:red_matter_block"|"equivalent:alchemical_coal_block"|"equivalent:mobius_fuel_block"|"equivalent:aeternalis_fuel_block")}
}
fn eye_use(h:&mut dyn ServerHost,p:PlayerRef,l:LevelRef,pos:[i32;3],f:[i32;3],face:BlockFace,state:BlockState,from:&str,slot:u32,held:ItemStack)->bool{
 if p.item_cooldown_percent(h,EYE).unwrap_or(0.)>0.{return true}
 let m=mode(&held,6) as usize;
 let c=gear::number(&held,CHARGE).clamp(0,4) as i32;
 let replace=matches!(m,3|4);
 let sample=h.living(p.entity()).and_then(|living|living.hand_item(h,Hand::Off))
  .filter(|sample|eye_buildable(&id(h,sample)))
  .or_else(||crate::configure::sample(&held).and_then(|id|stack(h,&id,1)))
  .or_else(||(!replace).then(||stack(h,from,1)).flatten());
 let Some(sample)=sample else{say(h,p,"将目标建筑方块放在副手");return true};
 let sample_id=id(h,&sample);
 let Some(price)=emc(&sample_id).filter(|_|plain(&sample)&&eye_buildable(&sample_id)).map(|r|r.2)else{say(h,p,"副手需要有 EMC 的普通建筑方块");return true};
 let Some(build)=h.item_block(sample.item()).and_then(|k|h.block_state_default(k))
  .filter(|st|h.block_states().has_block_entity(*st)==Some(false))else{return true};
 if replace && (!eye_buildable(from)||h.block_states().has_block_entity(state)!=Some(false)){return true}
 let Some(border)=l.world_border(h)else{return true};
 let axis=f.iter().position(|n|*n!=0).unwrap_or(1);
 let offset=|mut q:[i32;3],d:i32|{q[axis]=q[axis].saturating_add(f[axis]*d);q};
 let planar=|mut q:[i32;3],x:i32,y:i32|{
  q[(axis+1)%3]=q[(axis+1)%3].saturating_add(x);q[(axis+2)%3]=q[(axis+2)%3].saturating_add(y);q
 };
 let air=|h:&dyn Host,q:[i32;3]|l.block_state(h,q).is_some_and(|x|
    matches!(x.block().id(h).as_str(),"minecraft:air"|"minecraft:cave_air"|"minecraft:void_air"));
 let base=if replace{pos}else{offset(pos,1)};
 let mut candidates=vec![];
 match m {
  0=>candidates.push(base),
  5=>{candidates.extend((0..1+2*c).map(|d|offset(base,d)));}
  1|3=>{
   let mut queue=std::collections::VecDeque::from([(0i32,0i32)]);
   let mut seen=BTreeSet::from([(0i32,0i32)]);
   while let Some((x,y))=queue.pop_front(){
    let q=planar(pos,x,y);
    if !l.is_loaded(h,q)||l.block_state(h,q)!=Some(state)||!air(h,offset(q,1)){continue}
    candidates.push(if replace{q}else{offset(q,1)});
    for (dx,dy) in [(1,0),(-1,0),(0,1),(0,-1)]{
     let k=(x+dx,y+dy);if k.0.abs()<=c&&k.1.abs()<=c&&seen.insert(k){queue.push_back(k);}
    }
   }
  }
  _=>{for x in -c..=c{for y in -c..=c{candidates.push(planar(base,x,y));}}}
 }
 let targets=candidates.into_iter().take_while(|q|m!=5||air(h,*q)).filter(|q|{
  l.is_loaded(h,*q)&&f64::from(q[0])>=border[0]&&f64::from(q[2])>=border[1]&&
  f64::from(q[0])<border[2]&&f64::from(q[2])<border[3]&&p.may_use_item_at(h,*q,face,&sample)==Some(true)&&
  if replace{build!=state&&l.block_state(h,*q)==Some(state)}else{air(h,*q)}
 }).filter(|q|{
  let min=q.map(f64::from);
  l.entities_in(h,min,min.map(|x|x+1.)).is_some_and(|e|e.is_empty())
 }).take(81).collect::<Vec<_>>();
 if targets.is_empty(){return true}
 let prior=if replace{emc(from).map_or(0,|r|r.2)}else{0};
 let cost=(price-prior).max(0)*targets.len() as i64;
 let count=targets.len();
 let wrote=h.transaction(|h,_|{
  if cost>0 {crate::accessories::spend(h,p,slot,held,cost)?;}
  for q in targets {p.place_block(h,l,q,build,true).map_err(|_|())?;}
  Ok::<(),()>(())
 });
 if wrote.is_ok(){
  let _=p.set_item_cooldown(h,EYE,5);
  say(h,p,format!("{}：{} 格，消耗 {} EMC",EYE_NAMES[m],count,cost));
 }else{say(h,p,format!("缺少 {cost} EMC 或位置无法建造，没有扣费"));}
 true
}
const FLAGS:BlockUpdateFlags=BlockUpdateFlags::NEIGHBORS;
pub fn world_use(h:&mut dyn ServerHost,p:PlayerRef,click:&BlockClick<'_>,l:LevelRef,s:&ItemStack,n:&str)->bool{
 let pos=click.pos;
 let f=click.hit.face;
 let face=match f{[0,-1,0]=>BlockFace::Down,[0,1,0]=>BlockFace::Up,[0,0,-1]=>BlockFace::North,[0,0,1]=>BlockFace::South,[-1,0,0]=>BlockFace::West,[1,0,0]=>BlockFace::East,_=>return false};
 let associated=matches!(n,"philosophers_stone"|"destruction_catalyst"|"catalytic_lens"|"hyperkinetic_lens"|"harvest_goddess_band"|"zero_ring"|"arcana_ring"|"ignition_ring"|"mercurial_eye");
 if !associated{return false}
 let Some((state,from))=block_at(h,l,pos)else{return false};
 if p.may_use_item_at(h,pos,face,s)!=Some(true)||p.may_build(h)!=Some(true){return false}
 let sneaking=p.entity().is_shift_key_down(h)==Some(true);
 let Some((slot,held))=gear::held(h,p).filter(|(_,t)|t==s)else{return false};
 let opts=FLAGS|BlockUpdateFlags::CLIENTS;
 if n=="mercurial_eye" {return eye_use(h,p,l,pos,f,face,state,&from,slot,held);}
 if n=="philosophers_stone" {
  // Stretch the original daylight swaps only within a fixed batch, and only on a like block.
  let dest=match (from.as_str(),sneaking){
   ("minecraft:stone",false)=>"minecraft:cobblestone",("minecraft:cobblestone",false)=>"minecraft:stone",
   ("minecraft:stone"|"minecraft:cobblestone",true)=>"minecraft:grass_block",
   ("minecraft:dirt"|"minecraft:grass_block",false)=>"minecraft:sand",
   ("minecraft:grass_block"|"minecraft:dirt",true)=>"minecraft:cobblestone",
   ("minecraft:sand",false)=>"minecraft:grass_block",("minecraft:sand",true)=>"minecraft:cobblestone",
   ("minecraft:gravel",false)=>"minecraft:sandstone",("minecraft:sandstone",false)=>"minecraft:gravel",
   ("minecraft:water",true)=>"minecraft:ice",("minecraft:ice",_)=>"minecraft:water",
   ("minecraft:lava",true)=>"minecraft:obsidian",
   _=>return false
  };
  let Some(w)=standard(h,dest)else{return true};
  let c=gear::number(s,CHARGE).clamp(0,4) as i32;let shape=mode(s,3);
  // To respect placement hooks from other mods, replace only the clicked cell unless this
  // is a host/admin explicitly using a charged item.
  let level=p.permission_level(h).unwrap_or(0);
  let mut targets=vec![pos];
  if c>0&&level>=2{
   let a=f.iter().position(|x|*x!=0).unwrap_or(1);
   for x in -c..=c {for y in -c..=c{for z in 0..=c{
    if (shape==1&&z!=0)||(shape==2&&(x!=0||y!=0)){continue}
    let mut q=pos;q[a]-=f[a]*z;q[(a+1)%3]+=x;q[(a+2)%3]+=y;
    if q!=pos{targets.push(q);}
   }}}
  }
  for q in targets.into_iter().take(32){
   if l.is_loaded(h,q)&&p.may_use_item_at(h,q,face,s)==Some(true)&&l.block_state(h,q)==Some(state){
    let _=l.set_block(h,q,w,opts);
   }
  }
  return true
 }
 if n=="zero_ring" {return cmd(h,p,slot,held,n,"use")}
 if n=="ignition_ring" || (n=="arcana_ring"&&mode(s,4)==1) {
  if matches!(from.as_str(),"minecraft:campfire"|"minecraft:soul_campfire")&&
     l.block_property(h,pos,"lit").as_deref()==Some("false")&&l.block_property(h,pos,"waterlogged").as_deref()!=Some("true")
     &&let Ok(lit)=state.with(&h.block_states(),"lit","true"){
   return p.place_block(h,l,pos,lit,true).is_ok()
  }
  let q=std::array::from_fn(|i|pos[i]+f[i]);
  if fire_at(h,l,p,s,q){return true}
 }
 if n=="harvest_goddess_band"{
  if !sneaking{return plant_seeds(h,l,p,s,pos)}
  let Some((fertilizer,meal))=p.inventory_slots(h).unwrap_or_default().into_iter().find(|(i,s)|*i<36&&s.count()>=4&&s.item().id(h)=="minecraft:bone_meal")else{return true};
  let _=h.transaction(|h,_|{
   let mut applied=false;
   for x in -15..=15 {for z in -15..=15{
    let q=[pos[0]+x,pos[1],pos[2]+z];
    if within(h,l,q)&&p.may_use_item_at(h,q,face,s)==Some(true){
     applied|=l.bone_meal(h,q);
    }
   }}
   if !applied{return Err(())}
   p.set_inventory_slot(h,fertilizer,meal.shrink(4)).map_err(|_|())?;
   Ok(())
  });
  return true
 }
 if matches!(n,"destruction_catalyst"|"catalytic_lens"|"hyperkinetic_lens") {
  let full=id(h,s);if p.item_cooldown_percent(h,&full).unwrap_or(0.)>0. {return true}
  let c=gear::number(s,CHARGE).clamp(0,4) as i32;
  if n=="hyperkinetic_lens" || n=="catalytic_lens"&&sneaking {
   if !recharge(h,p,slot,held,128){say(h,p,"冲击需 128 EMC");return true}
   // Separate the visual shock from block damage; only hostile in-game mobs are affected.
   let at=pos.map(|n|f64::from(n)+0.5);
   let _=l.strike_lightning(h,at,true);
   let source="minecraft:magic";
   for e in nearby(h,l,at,2.+f64::from(c)).into_iter().filter(|e|hostile(h,*e)).take(8).collect::<Vec<_>>(){
    let _=e.hurt(h,source,8.+c as f32*4.,None,Some(p.entity()));
   }
   let _=p.set_item_cooldown(h,&full,16);return true
  }
  let axis=f.iter().position(|&n|n!=0).unwrap_or(1);
  let dismantle=|id:&str|id.strip_prefix("minecraft:").is_some_and(|x|matches!(x,"stone"|"cobblestone"|"dirt"|"grass_block"|"deepslate"|"cobbled_deepslate"|"andesite"|"diorite"|"granite"|"tuff"|"gravel"|"sand"|"netherrack"|"blackstone"|"end_stone")||x.ends_with("_ore"));
  let mut q=vec![pos];
  for d in 0..=c{for a in -1..=1{for b in -1..=1{
   if d==0&&a==0&&b==0{continue}
   let mut p=std::array::from_fn(|i|pos[i]-f[i]*d);p[(axis+1)%3]+=a;p[(axis+2)%3]+=b;q.push(p);
  }}}
  // The same player and server break callback are used for every cell, including protection mods.
  let work=q.into_iter().take(24).filter(|at|{
   p.may_use_item_at(h,*at,face,s)==Some(true)&&l.is_loaded(h,*at)&&
    l.block_state(h,*at).is_some_and(|st|h.block_states().has_block_entity(st)==Some(false)&&dismantle(&st.block().id(h)))
  }).take(9).collect::<Vec<_>>();
  if work.is_empty(){return true}
  if !recharge(h,p,slot,held,8*work.len() as i64){say(h,p,"毁灭燧石缺少 EMC");return true}
  for at in work{let _=p.destroy_block(h,at,true);}
  let _=p.set_item_cooldown(h,&full,14);
  return true
 }
 false
}

fn magnet_player(h:&mut dyn ServerHost,l:LevelRef,p:PlayerRef,at:[f64;3],r:f64){
 let Some(inv)=p.inventory_slots(h)else{return};
 let mut slots=std::array::from_fn(|_|None);
 for (i,s) in inv {if let Some(slot)=slots.get_mut(i as usize){*slot=Some(s);}}
 for e in nearby(h,l,at,r).into_iter().filter_map(|e|h.item_entity(e).map(|item|(e,item))).collect::<Vec<_>>().into_iter().take(64){
  let Some(s)=e.1.stack(h)else{continue};
  let max=h.max_stack_size(s.item()).unwrap_or(64);
  if plan_fill(&slots,&s,max,1).is_none(){continue}
  let Some(pos)=e.0.position(h)else{continue};
  let dir: [f64;3]=std::array::from_fn(|i|at[i]-pos[i]);
  let len=dir.iter().map(|n|n*n).sum::<f64>().sqrt();
  if !(0.01..15.).contains(&len){continue}
  let force=(1.-len/15.).powi(2)/len;
  let old=e.0.velocity(h).unwrap_or([0.;3]);
  let v=std::array::from_fn(|i|old[i]+dir[i]*force*if i==1{0.2}else{0.1});
  let _=e.0.set_velocity(h,v);
 }
}
pub(crate) fn repel_wind(h:&mut dyn ServerHost,l:LevelRef,p:PlayerRef,at:[f64;3],r:f64){
 for e in nearby(h,l,at,r).into_iter().filter(|e|*e!=p.entity()).take(128){
  if let Some(shot)=h.projectile(e) {
   if shot.owner(h)==Some(p.entity()){continue}
   if !matches!(entity_type(h,e).as_str(),"minecraft:arrow"|"minecraft:spectral_arrow"|"minecraft:trident"|"minecraft:fireball"|"minecraft:small_fireball"|"minecraft:wither_skull"|"minecraft:shulker_bullet"|"minecraft:wind_charge"|"minecraft:breeze_wind_charge"){continue}
  }else if !hostile(h,e){continue}
  let Some(pos)=e.position(h)else{continue};
  let d: [f64;3]=std::array::from_fn(|i|pos[i]-at[i]);
  let len=d.iter().map(|i|i*i).sum::<f64>().sqrt();
  if len<0.01 {continue}
  let old=e.velocity(h).unwrap_or([0.;3]);
  let v=std::array::from_fn(|i|old[i]+d[i]*(2./3.)/(len+0.1));
  let _=e.set_velocity(h,v);
 }
}
