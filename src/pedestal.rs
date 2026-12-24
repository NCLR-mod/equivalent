use super::*;
const PAD:&str="equivalent:dm_pedestal";
const TORCH:&str="equivalent:interdiction_torch";
const ITEMS:&[&str]=&["body_stone","soul_stone","life_stone","mind_stone","repair_talisman","black_hole_band","void_ring","zero_ring","ignition_ring","harvest_goddess_band","watch_of_flowing_time","swiftwolf_rending_gale","evertide_amulet","volcanite_amulet"];
fn active(n:&Compound)->bool{matches!(n.get(&"eq_active".into()),Some(Tag::Byte(1)))}
const WEATHER:&str="eq_allow_weather";
const WEATHER_AFTER:&str="eq_weather_after";
const XP:&str="equivalent:xp";
type Job=(String,[i32;3]);
static JOBS:OnceLock<Mutex<BTreeSet<Job>>>=OnceLock::new();
fn jobs()->&'static Mutex<BTreeSet<Job>> {JOBS.get_or_init(Mutex::default)}
type Boosts=BTreeMap<Job,(LevelRef,i64)>;
static BOOST:OnceLock<Mutex<Boosts>>=OnceLock::new();
fn watch_boost()->&'static Mutex<Boosts>{BOOST.get_or_init(Mutex::default)}
pub fn speed(dim:&str,l:LevelRef,pos:[i32;3],tick:i64)->u8{
 if watch_boost().lock().is_ok_and(|mut q|{
  q.retain(|(d,_),(ref_level,end)|d!=dim||(*ref_level==l&&*end>=tick));
  q.iter().any(|((d,origin),(_,end))|d==dim&&*end>=tick&&origin.iter().zip(pos).all(|(a,b)|a.abs_diff(b)<=4))
 }){2}else{1}
}
fn register_watch(dim:&str,l:LevelRef,pos:[i32;3],tick:i64){
 if let Ok(mut q)=watch_boost().lock(){
  q.retain(|(d,_),(ref_level,end)|d!=dim||(*ref_level==l&&*end>=tick));
  if q.len()<128{q.insert((dim.to_owned(),pos),(l,tick.saturating_add(5)));}
 }
}
fn weather_item(id:&str)->bool{matches!(id,"evertide_amulet"|"volcanite_amulet")}
fn harvest(h:&mut dyn ServerHost,l:LevelRef,pos:[i32;3],tick:i64){
    // Bounded rotation through the three layers around a pedestal. Use the
    // world's real random-tick rules (soil, light and native crop events).
    let salt=i64::from(pos[0]).wrapping_mul(7919)^i64::from(pos[2]).wrapping_mul(1543);
    for step in 0..16 {
        let n=(tick.wrapping_add(salt).wrapping_add(step*31)).rem_euclid(243) as i32;
        let q=[pos[0].saturating_add(n%9-4),pos[1].saturating_add(n/81-1),pos[2].saturating_add((n/9)%9-4)];
        if l.is_loaded(h,q) && l.block_state(h,q).is_some_and(|state|
            matches!(state.block().id(h).as_str(),"minecraft:wheat"|"minecraft:carrots"|"minecraft:potatoes"|"minecraft:beetroots"|"minecraft:nether_wart"|"minecraft:melon_stem"|"minecraft:pumpkin_stem"|"minecraft:cocoa"|"minecraft:sweet_berry_bush")) {
            let _=l.block_random_tick(h,q);
        }
    }
}
fn mind_capture(h:&mut dyn ServerHost,l:LevelRef,dim:&str,be:BlockEntityRef,center:[f64;3],mut stone:ItemStack){
    let orbs=h.experience_orbs(dim,center.map(|x|x-7.),center.map(|x|x+7.));
    for orb in orbs.into_iter().take(24){
        if orb.value<=0||orb.count==0{continue}
        let Some(entity)=h.entity(orb.id)else{continue};
        let delta=std::array::from_fn::<_,3,_>(|i|center[i]-orb.position[i]);
        let distance=delta.iter().map(|d|d*d).sum::<f64>().sqrt();
        if distance>7.{continue}
        if distance>=1.1 {
            let _=entity.set_velocity(h,delta.map(|d|d*0.28/distance));
            continue
        }
        let stored=gear::number(&stone,XP).clamp(0,i32::MAX as i64);
        let gain=i64::from(orb.value)*i64::from(orb.count);
        if gain>i32::MAX as i64-stored{continue}
        let mut new=stone.clone();
        let mut custom=gear::data(&new);custom.insert(XP.into(),Tag::Long(stored+gain));
        if !gear::apply(&mut new,custom){continue}
        let done=h.transaction(|h,t|{
            if h.level(dim)!=Some(l)||be.item_slot(h,0).ok().flatten().as_ref()!=Some(&stone){return Err(())}
            if be.set_item_slot(h,t,0,Some(new.clone())).ok()!=Some(true)||!entity.discard(h){return Err(())}
            Ok(())
        });
        if done.is_ok(){stone=new;}
    }
}
pub fn flush(h:&mut dyn ServerHost){
    let dim=h.dimension().to_string();
    let work=if let Ok(mut q)=jobs().lock(){
        let work=q.iter().filter(|(d,_)|d==&dim).cloned().collect::<Vec<_>>();
        for key in &work{q.remove(key);}
        work
    }else{return};
    let Some(l)=h.level(&dim)else{return};
    let tick=l.game_time(h).unwrap_or(0);
    for (_,pos) in work{
        if !l.block_state(h,pos).is_some_and(|s|s.block().id(h)==PAD){continue}
        let Some(be)=h.block_entity(l,pos)else{continue};
        let Some(data)=be.data(h).filter(active)else{continue};
        let Some(item)=be.item_slot(h,0).ok().flatten()else{continue};
        let id=item.item().id(h);
        let Some(n)=id.strip_prefix("equivalent:")else{continue};
        let center=pos.map(|x|f64::from(x)+0.5);
        match n{
            "mind_stone"=>mind_capture(h,l,&dim,be,center,item),
            "harvest_goddess_band"=>harvest(h,l,pos,tick),
            n if weather_item(n) && dim=="minecraft:overworld" && matches!(data.get(&WEATHER.into()),Some(Tag::Byte(1)))=>{
                if matches!(data.get(&WEATHER_AFTER.into()),Some(Tag::Long(next)) if *next>tick){continue}
                let rain=n=="evertide_amulet";
                let duration=6000+tick.rem_euclid(12000) as i32;
                if l.set_weather(h,if rain{0}else{6000},if rain{duration}else{0},rain,false){
                    let mut v=Compound::default();v.insert(WEATHER_AFTER.into(),Tag::Long(tick.saturating_add(600)));
                    let _=be.merge_data(h,v);
                }
            }
            _=>{}
        }
    }
}
pub fn register(r:&mut dyn Registrar){
 for t in ["dm_pedestal","interdiction_torch"]{
  let kind=r.block_entity_type(t).blocks(&[t]).build();
  r.block_entity_part(&kind,Pedestal).expect("registered pedestal/torch");
 }
 let key=r.block_key(PAD);
 r.block_container(&key,ModContainer{slots:1,faces:std::array::from_fn(|_|Vec::new()),inputs:Vec::new(),outputs:Vec::new(),menu:None,facing:None});
}
pub fn click(h:&mut dyn ServerHost,p:PlayerRef,e:&BlockClick<'_>)->bool{
 if !matches!(e.hand,Hand::Main)||!allowed(h,p){return false}
 let Some(l)=p.level(h)else{return false};
 if !l.block_state(h,e.pos).is_some_and(|s|s.block().id(h)==PAD){return false}
 let Some(be)=h.block_entity(l,e.pos)else{return true};
 let physical=be.item_slot(h,0).ok().flatten();
 if p.entity().is_shift_key_down(h)==Some(true) {
  if let Some(item)=physical {
   let got=h.transaction(|h,t|{
    let max=h.max_stack_size(item.item()).ok_or(())?;
    let mut inv=std::array::from_fn(|_|None);
    for (i,s) in p.inventory_slots(h).ok_or(())? {if let Some(i)=inv.get_mut(i as usize){*i=Some(s);}}
    let plan=plan_fill(&inv,&item,max,item.count()).ok_or(())?;
    for (i,s) in plan{p.set_inventory_slot(h,i,Some(s)).map_err(|_|())?;}
    if be.set_item_slot(h,t,0,None).ok()!=Some(true){return Err(())}
    let mut c=Compound::default();c.insert("eq_display".into(),string(""));c.insert("eq_active".into(),Tag::Byte(0));
    c.insert(WEATHER.into(),Tag::Byte(0));c.insert(WEATHER_AFTER.into(),Tag::Long(0));
    let _=be.merge_data(h,c);Ok(())
   });
   say(h,p,if got.is_ok(){"已取下法器"}else{"背包已满，法器未取下"});
  }else{say(h,p,"手持法器右击放上；再右击开关；潜行右击取回。");}
 }else if physical.is_none(){
  let Some((slot,s))=gear::held(h,p)else{return true};
  let id=s.item().id(h);
  if !id.strip_prefix("equivalent:").is_some_and(|id|ITEMS.contains(&id)){say(h,p,"请手持可用的戒指、护符、宝石或怀表");return true}
  let done=h.transaction(|h,t|{
   if be.set_item_slot(h,t,0,Some(preview(&s))).ok()!=Some(true){return Err(())}
   p.set_inventory_slot(h,slot,s.shrink(1)).map_err(|_|())?;
   let mut c=Compound::default();c.insert("eq_active".into(),Tag::Byte(0));c.insert("eq_display".into(),string(&id));
   c.insert(WEATHER.into(),Tag::Byte(0));c.insert(WEATHER_AFTER.into(),Tag::Long(0));
   let _=be.merge_data(h,c);Ok(())
  });
  if done.is_ok(){say(h,p,"法器已安放，再右击开启");}
 }else if let Some(data)=be.data(h){
  let on=!active(&data);
  let weather=physical.as_ref().is_some_and(|item|item.item().id(h).strip_prefix("equivalent:").is_some_and(weather_item));
  let mut c=Compound::default();c.insert("eq_active".into(),Tag::Byte(i8::from(on)));
  c.insert(WEATHER.into(),Tag::Byte(i8::from(on&&weather&&p.permission_level(h).unwrap_or(0)>=2)));
  c.insert(WEATHER_AFTER.into(),Tag::Long(0));
  if be.merge_data(h,c).ok()==Some(true){
   if !on&&let Ok(mut q)=watch_boost().lock(){q.remove(&(h.dimension().to_owned(),e.pos));}
   say(h,p,if on{"暗物质台座已激活"}else{"暗物质台座已关闭"});}
 }
 true
}
struct Pedestal;
#[mod_api::horizon_part] impl BlockPart for Pedestal{}
#[mod_api::horizon_part]
impl BlockEntityPart for Pedestal{
 fn block_entity_ticks(&self,_:&dyn Host,e:&mut BlockEntityTicksEvent<'_>){e.ticks=true;}
 fn block_entity_tick(&self,h:&mut dyn ServerHost,e:&mut BlockEntityTickEvent<'_>){
  *e.reply=BlockEntityTickReply::Unchanged;
  let Some(l)=h.level(h.dimension())else{return};
  let tick=l.game_time(h).unwrap_or(0);
  let center=e.pos.map(|n|f64::from(n)+0.5);
  if e.entity.id()==TORCH {
   if tick%10==0{crate::powers::repel(h,l,center,8.);}
   return
  }
  if !active(&e.entity.nbt){return}
  let Some(s)=e.entity.items.first().and_then(Option::as_ref)else{return};
  let id=s.item().id(h);
  let Some(n)=id.strip_prefix("equivalent:")else{return};
  if n=="watch_of_flowing_time"&&tick%4==0{register_watch(h.dimension(),l,e.pos,tick);}
  let timed=n=="mind_stone"&&tick%5==0||n=="harvest_goddess_band"&&tick%20==0||weather_item(n)&&tick%20==0;
  if timed && let Ok(mut q)=jobs().lock() && q.len()<256 {q.insert((h.dimension().to_string(),e.pos));}
  if tick%20!=0{return}
  if matches!(n,"black_hole_band"|"void_ring"){crate::powers::magnet(h,l,center,8.);return}
  if n=="swiftwolf_rending_gale"{crate::powers::repel(h,l,center,8.);return}
  if n=="watch_of_flowing_time"{
   // Never re-enter another mod's block tick from an extracted block entity.
   for e in crate::powers::nearby(h,l,center,5.).into_iter().take(16).collect::<Vec<_>>(){
    if crate::powers::hostile(h,e) && let Some(v)=e.velocity(h){let _=e.set_velocity(h,[v[0]*0.5,v[1],v[2]*0.5]);}
   }
   return
  }
  for ent in crate::powers::nearby(h,l,center,7.).into_iter().take(24).collect::<Vec<_>>(){
   if n=="ignition_ring"&&crate::powers::hostile(h,ent){let _=ent.set_remaining_fire_ticks(h,40);continue}
   let Some(eid)=ent.uuid(h)else{continue};
   let Some(p)=h.player(eid).filter(|p|allowed(h,*p))else{continue};
   let Some(living)=h.living(ent)else{continue};
   match n {
    "life_stone"|"soul_stone"|"body_stone"=>{
     if n!="body_stone" && matches!((living.health(h),living.max_health(h)),(Some(a),Some(b))if a>0.&&a<b){let _=living.heal(h,1.);}
     if n!="soul_stone"&&let Some(f)=p.food(h)&&f.level<20{let _=p.set_food_level(h,f.level+1);}
    }
    "zero_ring"=>{let _=ent.clear_fire(h);}
    "volcanite_amulet"=>{gear::effect(h,living,"minecraft:fire_resistance",50);}
    "evertide_amulet"=>{gear::effect(h,living,"minecraft:water_breathing",50);}
    "repair_talisman"=>{
     for (slot,mut s) in p.inventory_slots(h).unwrap_or_default(){
      if slot>=36||!s.is_damaged()||!s.item().id(h).starts_with("minecraft:"){continue}
      s.set_damage(s.damage().saturating_sub(1));let _=p.set_inventory_slot(h,slot,Some(s));
     }
    }
    _=>{}
   }
  }
 }
 fn block_entity_update_tag(&self,e:&mut BlockEntityUpdateTagEvent<'_>)->Option<Compound>{
  if e.entity.id()!=PAD{return None}
  // The menu's authoritative slot supplies the data. A bare id is enough for display.
  // Its canonical ID is copied separately during normal tick/placement.
  let mut out=Compound::default();
  out.insert("eq_display".into(),e.entity.nbt.get(&"eq_display".into()).cloned().unwrap_or_else(||string("")));
  Some(out)
 }
 fn block_entity_submit(&self,h:&dyn ClientHost,e:&mut BlockEntitySubmitEvent<'_>){
  if e.block!=PAD{return}
  let Some(Tag::String(id))=e.entity.nbt.get(&"eq_display".into())else{return};
  let id=id.to_string_lossy();
  let Some(item)=stack(h,&id,1)else{return};
  let angle=((e.draw.game_time()%100) as f32+e.draw.partial())*3.6;
  e.draw.push();e.draw.translate([0.5,0.86,0.5]);e.draw.rotate_about([0.,1.,0.],angle,[0.;3]);
  e.draw.scale([0.65;3]);let _=e.draw.item(&item,ItemDisplayContext::Ground,None,0);e.draw.pop();
 }
}
