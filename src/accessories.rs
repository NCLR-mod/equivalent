use super::*;
const ACTIVE:&str="equivalent:active";
const XP:&str="equivalent:xp";
const ROD:&str="equivalent:rod_depth";
const HEALING:&[&str]=&["body_stone","soul_stone","life_stone"];
fn name(h:&dyn Host,s:&ItemStack)->String{s.item().id(h)}
fn toggleable(s:&str)->bool{HEALING.contains(&s)||s=="mind_stone"}
pub(crate) fn set_flag(h:&mut dyn ServerHost,p:PlayerRef,slot:u32,mut s:ItemStack,key:&str,value:i64)->bool{
 let mut t=gear::data(&s);if value==0{t.remove(&key.into());}else{t.insert(key.into(),Tag::Long(value));}
 let id=s.item().id(h);
 let mut patch=s.components().map(Compound::from).unwrap_or_default();
 if t.is_empty(){patch.remove(&"minecraft:custom_data".into());}
 else{patch.insert("minecraft:custom_data".into(),Tag::Compound(t));}
 if key==ACTIVE{
  if value==0{patch.remove(&"minecraft:item_model".into());}
  else if !matches!(id.as_str(),"equivalent:arcana_ring"|"equivalent:ignition_ring"|"equivalent:swiftwolf_rending_gale"){patch.insert("minecraft:item_model".into(),string(&if id=="equivalent:swiftwolf_rending_gale"{format!("{id}_fly")}else{format!("{id}_on")}));}
 }
 s.set_components(patch).is_ok()&&p.set_inventory_slot(h,slot,Some(s)).is_ok()
}
// Spend only energy already present in a carried Klein Star, or consume a real
// unit of vanilla/ProjectE fuel leaving its change in the accessory.
pub(crate) fn spend(h:&mut dyn ServerHost,p:PlayerRef,slot:u32,mut item:ItemStack,price:i64)->Result<(),()>{
 if price<0{return Err(())}
 if price==0{return Ok(())}
 let inv=p.inventory_slots(h).ok_or(())?;
 if !inv.iter().any(|(j,s)|*j==slot&&s==&item){return Err(())}
 let mut data=gear::data(&item);
 let own=gear::number(&item,"equivalent:reserve").clamp(0,73728);
 let mut remaining=price.saturating_sub(own).max(0);
 let mut change=(own-price).max(0);
 let mut writes=Vec::new();
 for (i,mut s) in inv.iter().cloned().filter(|(i,_)|*i<36&&*i!=slot){
  if remaining==0{break}
  if let Some((stored,_))=gear::star_amount(h,&s) {
   let taken=stored.min(remaining);if taken==0{continue}
   if !gear::write_star(&mut s,stored-taken){return Err(())}
   remaining-=taken;writes.push((i,Some(s)));
  }
 }
 for (i,s) in inv.into_iter().filter(|(i,_)|*i<36&&*i!=slot){
  if remaining==0{break}
  let unit=fuel_value(h,&s);
  if unit==0{continue}
  let n=((remaining-1)/unit+1).min(i64::from(s.count())) as u32;
  let paid=i64::from(n)*unit;
  change+=(paid-remaining).max(0);
  remaining=(remaining-paid).max(0);
  writes.push((i,s.shrink(n)));
 }
 if remaining!=0{return Err(())}
 if change>0 {data.insert("equivalent:reserve".into(),Tag::Long(change));}
 else{data.remove(&"equivalent:reserve".into());}
 if data.is_empty(){
  let mut patch=item.components().map(Compound::from).unwrap_or_default();
  patch.remove(&"minecraft:custom_data".into());
  item.set_components(patch).map_err(|_|())?;
 }else if !gear::apply(&mut item,data){return Err(())}
 for (i,out) in writes{p.set_inventory_slot(h,i,out).map_err(|_|())?;}
 p.set_inventory_slot(h,slot,Some(item)).map_err(|_|())?;
 Ok(())
}
fn fuel_value(h:&dyn Host,s:&ItemStack)->i64{
 if !plain(s){return 0}
 let id=name(h,s);
 match id.as_str(){
  "minecraft:charcoal"|"minecraft:coal"|"equivalent:alchemical_coal"|"equivalent:mobius_fuel"|"equivalent:aeternalis_fuel"|
  "equivalent:alchemical_coal_block"|"equivalent:mobius_fuel_block"|"equivalent:aeternalis_fuel_block"=>emc(&id).map(|r|r.2).unwrap_or(0),
  _=>0,
 }
}
fn can_spend(h:&dyn Host,p:PlayerRef,slot:u32,price:i64)->bool{
 p.inventory_slots(h).unwrap_or_default().into_iter().filter(|(i,_)|*i<36&&*i!=slot).fold(0i64,|n,(_,s)|{
  n.saturating_add(gear::star_amount(h,&s).map_or_else(||i64::from(s.count()).saturating_mul(fuel_value(h,&s)),|(v,_)|v))
 })>=price
}
fn base_xp(l:i32)->i64{
 let n=i64::from(l.clamp(0,25000));
 if n<17{n*n+6*n}
 else if n<32{(5*n*n-81*n+720)/2}
 else{(9*n*n-325*n+4440)/2}
}
fn xp(h:&dyn Host,p:PlayerRef)->Option<i64>{
 let e=p.experience(h)?;let level=e.level.clamp(0,25000);
 let next=base_xp(level+1)-base_xp(level);
 Some(base_xp(level)+(e.progress.clamp(0.,1.)*next as f32).round() as i64)
}
fn set_xp(h:&mut dyn ServerHost,p:PlayerRef,n:i64)->bool{
 if !(0..base_xp(25000)).contains(&n){return false}
 let mut l=0;let mut r=25000;
 while l+1<r{let m=(l+r)/2;if base_xp(m)<=n{l=m}else{r=m}}
 p.set_experience_levels(h,l)&&p.set_experience_points(h,(n-base_xp(l)) as i32)
}
fn xp_transfer(h:&mut dyn ServerHost,p:PlayerRef,slot:u32,s:ItemStack,deposit:bool)->Result<i64,()>{
 h.transaction(|h,_|{
 let now=xp(h,p).ok_or(())?;
 let saved=gear::number(&s,XP).clamp(0,2_147_483_647);
 let n=if deposit {50.min(now).min(2_147_483_647-saved)}else{-50.min(saved)};
 if n==0{return Ok(saved)}
 if !set_xp(h,p,now-n)||!set_flag(h,p,slot,s,XP,saved+n){return Err(())}
 Ok(saved+n)
 })
}
pub fn command(h:&mut dyn ServerHost,p:PlayerRef,cmd:&str)->bool{
 let Some((slot,s))=gear::held(h,p)else{return false};
 let id=name(h,&s);let Some(id)=id.strip_prefix("equivalent:")else{return false};
 if let Some(tier)=id.strip_prefix("divining_rod_").and_then(|n|n.parse::<i64>().ok())
   && (1..=3).contains(&tier) && cmd=="mode" {
  let n=(gear::number(&s,ROD).clamp(0,tier-1)+1)%tier;
  if set_flag(h,p,slot,s,ROD,n){say(h,p,format!("探知之杖深度：{} 格",[3,16,64][n as usize]));}return true
 }
 if cmd=="extra"&&crate::bolts::cast(h,p,slot,s.clone()){return true}
 if crate::powers::cmd(h,p,slot,s.clone(),id,cmd){return true}
 if cmd=="toggle" && toggleable(id){
  let n=i64::from(gear::number(&s,ACTIVE)==0);
  if set_flag(h,p,slot,s,ACTIVE,n){say(h,p,if n>0{"已开启"}else{"已关闭"});}
  return true
 }
 if cmd=="repair" {return repair_powder(h,p,slot,s);}
 false
}
fn repair_powder(h:&mut dyn ServerHost,p:PlayerRef,slot:u32,s:ItemStack)->bool{
 let id=s.item().id(h);
 let quality=match id.as_str(){
  "equivalent:low_covalence_dust"=>4,"equivalent:medium_covalence_dust"=>16,"equivalent:high_covalence_dust"=>64,_=>return false};
 let off=h.living(p.entity()).and_then(|l|l.hand_item(h,Hand::Off));
 let Some(mut target)=off.filter(|s|repairable(h,s))else{say(h,p,"请把要修的原版工具或护甲放在副手");return true};
 let result=h.transaction(|h,_|{
  let l=h.living(p.entity()).ok_or(())?;
  let count=target.damage().div_ceil(quality).min(s.count());
  target.set_damage(target.damage().saturating_sub(count*quality));
  if !l.set_equipment(h,EquipmentSlot::OffHand,Some(target)).map_err(|_|())?{return Err(())}
  p.set_inventory_slot(h,slot,s.shrink(count)).map_err(|_|())?;
  Ok(())
 });
 say(h,p,if result.is_ok(){"已用共价粉修复副手装备"}else{"修复未完成"});true
}
fn repairable(h:&dyn Host,s:&ItemStack)->bool{
 s.count()==1&&s.is_damaged()&&name(h,s).starts_with("minecraft:")&&h.max_damage(s.item()).unwrap_or(0)>0
}
pub fn use_item(h:&mut dyn ServerHost,p:PlayerRef,click:&ItemClick<'_>)->bool{
 if click.hand!=Hand::Main||!allowed(h,p){return false}
 let id=click.stack.item().id(h);
 let Some(id)=id.strip_prefix("equivalent:") else{return false};
 if crate::bolts::amulet(&format!("equivalent:{id}")).is_some(){
  return gear::held(h,p).filter(|(_,s)|s==click.stack).is_some_and(|(slot,s)|crate::bolts::cast(h,p,slot,s))
 }
 if !toggleable(id)&&!crate::powers::accepts(id){return false}
 let Some((slot,s))=gear::held(h,p).filter(|(_,s)|s==click.stack) else{return true};
 if crate::powers::cmd(h,p,slot,s.clone(),id,"use"){return true}
 if !toggleable(id){return false}
 let sneaking=p.entity().is_shift_key_down(h)==Some(true);
 if id=="mind_stone"&&!sneaking{
  if gear::number(&s,ACTIVE)!=0{
   say(h,p,format!("念之宝石已存 {} 点经验；潜行使用可停止吸收",gear::number(&s,XP)));
  }else if let Ok(n)=xp_transfer(h,p,slot,s,false){say(h,p,format!("念之宝石剩余 {n} 点经验"));}
 }else{
  let _=command(h,p,"toggle");
 }
 true
}
pub fn inventory_tick(h:&mut dyn ServerHost,p:PlayerRef,n:i32)->bool {
 if !allowed(h,p)||n%10!=0{return false}
 let Some(inv)=p.inventory_slots(h)else{return false};
 let mut flying=false;let mut repaired=false;let mut healed=false;let mut fed=false;let mut took_xp=false;let mut first_power=BTreeSet::new();
 let l=h.living(p.entity());
 for (slot,s) in &inv {
  if *slot>=36{continue}
  let full=s.item().id(h);
  let Some(id)=full.strip_prefix("equivalent:") else{continue};
  crate::powers::inv_tick(h,p,n,*slot,s.clone(),id,&mut first_power);
  if id=="repair_talisman"&&n%20==0&&!repaired{
   repaired=true;
   for (i,t) in &inv {
    if *i>=36||!repairable(h,t){continue}
    let mut next=t.clone();next.set_damage(t.damage().saturating_sub(1));
    let _=p.set_inventory_slot(h,*i,Some(next));
   }
   if let Some(l)=l{
    for i in [EquipmentSlot::Head,EquipmentSlot::Chest,EquipmentSlot::Legs,EquipmentSlot::Feet,EquipmentSlot::OffHand]{
     if let Some(mut s)=l.equipment(h,i).filter(|s|repairable(h,s)){s.set_damage(s.damage().saturating_sub(1));let _ = l.set_equipment(h,i,Some(s));}
    }
   }
  }
  if id=="volcanite_amulet" && let Some(l)=l{gear::effect(h,l,"minecraft:fire_resistance",24);}
  if id=="arcana_ring"{flying=true;let _=p.entity().reset_fall_distance(h);}
  if id=="swiftwolf_rending_gale"&&!flying {
   let Some(abilities)=p.abilities(h)else{continue};
   let ward=gear::number(s,ACTIVE)!=0;
   let rate=if ward&&abilities.flying{16}else if ward||abilities.flying{8}else{0};
   let funded=if rate==0{gear::number(s,"equivalent:reserve")>0||can_spend(h,p,*slot,64)}
     else{crate::powers::passive_fuel(h,p,*slot,s.clone(),n,rate)};
   if funded {
    flying=true;let _=p.entity().reset_fall_distance(h);
    if ward&&let (Some(l),Some(pos))=(p.level(h),p.entity().position(h)){crate::powers::repel_wind(h,l,p,pos,5.);}
   }
  }
  if gear::number(s,ACTIVE)==0{continue}
  if id=="mind_stone"&&!took_xp{
   took_xp=true;let _=xp_transfer(h,p,*slot,s.clone(),true);
  }
  if !HEALING.contains(&id)||n%20!=0{continue}
  let feed=!fed&&id!="soul_stone"&&p.food(h).is_some_and(|f|f.level<20);
  let heal=!healed&&id!="body_stone"&&l.is_some_and(|l|matches!((l.health(h),l.max_health(h)),(Some(a),Some(b)) if a>0.&&a<b));
  if !(feed||heal){continue}
  if h.transaction(|h,_|spend(h,p,*slot,s.clone(),64)).is_err(){continue}
  if feed && let Some(f)=p.food(h){fed=p.set_food_level(h,(f.level+2).min(20));if fed{let _=p.set_saturation(h,20.);}}
  if heal && let Some(l)=l{healed=l.heal(h,2.);}
 }
 flying
}
pub fn use_block(h:&mut dyn ServerHost,p:PlayerRef,click:&BlockClick<'_>)->bool {
 if click.hand!=Hand::Main||!allowed(h,p){return false}
 let Some(s)=click.stack else{return false};let id=s.item().id(h);
 let Some(l)=p.level(h)else{return false};
 if let Some(n)=id.strip_prefix("equivalent:") && crate::powers::world_use(h,p,click,l,s,n){return true}
 let f=click.hit.face;
 let face=match f{[0,-1,0]=>BlockFace::Down,[0,1,0]=>BlockFace::Up,[0,0,-1]=>BlockFace::North,[0,0,1]=>BlockFace::South,[-1,0,0]=>BlockFace::West,[1,0,0]=>BlockFace::East,_=>return false};
 if let Some(tier)=id.strip_prefix("equivalent:divining_rod_").and_then(|n|n.parse::<i64>().ok()).filter(|n|(1..=3).contains(n)){
  if p.item_cooldown_percent(h,&id).unwrap_or(0.)>0.{return true}
  let _=p.set_item_cooldown(h,&id,20);
  let depth=[3,16,64][gear::number(s,ROD).clamp(0,tier-1) as usize];
  let axis=f.iter().position(|x|*x!=0).unwrap_or(1);
  let mut total=0i64;let mut count=0i64;let mut best=Vec::<Row>::new();
  let mut seen=std::collections::HashMap::new();
  for d in 0..depth{
   for a in -1..=1{for b in -1..=1{
    let mut q=std::array::from_fn(|i|click.pos[i]-f[i]*d);
    q[(axis+1)%3]+=a;q[(axis+2)%3]+=b;
    if let Some(st)=l.block_state(h,q) {
     let row=*seen.entry(st.block()).or_insert_with(||emc(&st.block().id(h)));
     count+=1;
     if let Some(row)=row{total+=row.2;if !best.contains(&row){best.push(row);}}
    }
   }}
  }
  best.sort_unstable_by_key(|r|std::cmp::Reverse(r.2));let best=best.iter().take((tier-1) as usize).map(|r|format!("{} {}",r.1,r.2)).collect::<Vec<_>>().join(" / ");
  say(h,p,format!("探测 {depth} 格，平均 EMC：{}  {best}",total/count.max(1)));return true
 }
 if matches!(id.as_str(),"equivalent:evertide_amulet"|"equivalent:volcanite_amulet"){
  if p.entity().is_shift_key_down(h)==Some(true){return false}
  let fluid=if id.ends_with("evertide_amulet"){"minecraft:water"}else{"minecraft:lava"};
  let at=std::array::from_fn(|i|click.pos[i]+f[i]);
  if !l.is_loaded(h,at)||p.may_use_item_at(h,at,face,s)!=Some(true)||p.may_build(h)!=Some(true){return true}
  if !l.world_border(h).is_some_and(|r|at[0] as f64>=r[0]&&at[2] as f64>=r[1]&&(at[0] as f64)<r[2]&&(at[2] as f64)<r[3]){return true}
  if !l.block_state(h,at).is_some_and(|s|matches!(s.block().id(h).as_str(),"minecraft:air"|"minecraft:cave_air"|"minecraft:void_air")){return true}
  if fluid=="minecraft:water"&&p.dimension(h).is_some_and(|d|d.to_string()=="minecraft:the_nether"){say(h,p,"下界无法放水");return true}
  let Some(wanted)=h.block_key(fluid).and_then(|k|h.block_state_default(k))else{return true};
  let done=h.transaction(|h,_|{
   if fluid=="minecraft:lava"{
    let (i,item)=gear::held(h,p).filter(|(_,a)|a==s).ok_or(())?;
    spend(h,p,i,item,32)?;
   }
   if l.set_block(h,at,wanted,BlockUpdateFlags::NEIGHBORS|BlockUpdateFlags::CLIENTS).ok()==Some(true){Ok(())}else{Err(())}
  });
  if done.is_err()&&fluid=="minecraft:lava"{say(h,p,"熔焰护符需 32 EMC，或目标位置不允许放置");}
  return true
 }
 false
}
