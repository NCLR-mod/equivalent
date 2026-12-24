use super::*;
type Key=(String,u32);
#[derive(Clone, Copy)]
pub(crate) enum RingBolt{Snow,Fire,Wind}
enum Kind{Amulet(bool),Ring(RingBolt,String),Arrow}
struct Bolt{owner:u128,entity:u32,kind:Kind,expires:i64}
static SHOTS:OnceLock<Mutex<BTreeMap<Key,Bolt>>>=OnceLock::new();
fn shots()->&'static Mutex<BTreeMap<Key,Bolt>>{SHOTS.get_or_init(Mutex::default)}
pub fn pending()->bool{shots().lock().is_ok_and(|s|!s.is_empty())}
pub fn sweep(h:&mut dyn ServerHost){
 let dim=h.dimension().to_owned();let Some(now)=h.level(&dim).and_then(|l|l.game_time(h))else{return};
 // Drop the lock before calling any host operation that could fire a nested hook.
 let tracked=shots().lock().map(|s|s.iter().filter(|((d,_),b)|d==&dim&&matches!(b.kind,Kind::Arrow))
   .map(|((_,id),b)|(*id,b.entity,b.expires)).collect::<Vec<_>>()).unwrap_or_default();
 let mut stopped=vec![];
 for (id,owner,expiry) in tracked{
   if expiry<now{stopped.push(id);continue}
   if let Some(e)=h.entity(id){guide(h,e,owner);}else{stopped.push(id);}
 }
 let dim=dim.to_owned();
 if let Ok(mut s)=shots().lock(){s.retain(|(d,id),b|d!=&dim||(!stopped.contains(id)&&b.expires>=now));}
}
pub fn amulet(id:&str)->Option<bool>{match id{"equivalent:evertide_amulet"=>Some(false),"equivalent:volcanite_amulet"=>Some(true),_=>None}}
pub fn cast(h:&mut dyn ServerHost,p:PlayerRef,slot:u32,item:ItemStack)->bool{
 let id=item.item().id(h);let Some(lava)=amulet(&id)else{return false};
 if !allowed(h,p)||p.item_cooldown_percent(h,&id).unwrap_or(0.)>0.{return true}
 let dim=h.dimension().to_owned();
 if !lava&&dim=="minecraft:the_nether"{say(h,p,"下界无法放水");return true}
 let Some(now)=p.level(h).and_then(|l|l.game_time(h))else{return true};
 let Some(living)=h.living(p.entity())else{return true};
 let Some(carrier)=stack(h,if lava{"minecraft:magma_cream"}else{"minecraft:snowball"},1)else{return true};
 let Ok(kind)=Identifier::parse("minecraft:snowball")else{return true};
 sweep(h);
 if shots().lock().map_or(true,|s|s.len()>=128){return true}
 let shot=h.transaction(|h,_|{
  if lava{crate::accessories::spend(h,p,slot,item,32)?;}
  h.spawn_projectile_from_rotation(living,&kind,&carrier,0.,1.5,0.).ok_or(())
 });
 match shot {
  Ok(projectile)=>{
   if let Ok(mut s)=shots().lock(){s.insert((dim,projectile.entity().id()),Bolt{owner:p.uuid(),entity:p.entity().id(),kind:Kind::Amulet(lava),expires:now.saturating_add(80)});}
   let _=p.set_item_cooldown(h,&id,12);
  }
  Err(())=>say(h,p,if lava{"熔焰护符需要 32 EMC，或无法发射"}else{"无法发射水弹"}),
 }
 true
}
pub fn impact(h:&mut dyn ServerHost,e:&ProjectileImpactEvent<'_>){
 if e.cancelled||!matches!(e.kind,"minecraft:snowball"|"minecraft:arrow"){return}
 let key=(e.dimension.to_owned(),e.projectile);
 let Some(b)=shots().lock().ok().and_then(|mut s|s.remove(&key))else{return};
 let Some(p)=h.player(b.owner).filter(|p|p.entity().id()==b.entity&&e.owner==b.entity&&allowed(h,*p)
     &&p.dimension(h).is_some_and(|d|d.to_string()==e.dimension))else{return};
 let Some(l)=p.level(h).filter(|l|l.game_time(h).is_some_and(|t|t<=b.expires))else{return};
 let Some(player_pos)=p.entity().position(h)else{return};
 if player_pos.into_iter().zip(e.at).map(|(a,b)|(a-b).powi(2)).sum::<f64>()>4096.{return}
 let lava=match b.kind{
  Kind::Amulet(lava)=>lava,
  Kind::Ring(shot,item)=>{ring_impact(h,p,l,e,shot,&item);return},
  Kind::Arrow=>return,
 };
 if let Some(entity)=e.entity.and_then(|id|h.entity(id)){
  if lava {
   if powers::hostile(h,entity){let _=entity.set_remaining_fire_ticks(h,100);}
  }else{let _=entity.clear_fire(h);}
  return
 }
 let [x,y,z]=e.face;
 let face=match [x,y,z]{[0,-1,0]=>BlockFace::Down,[0,1,0]=>BlockFace::Up,[0,0,-1]=>BlockFace::North,[0,0,1]=>BlockFace::South,[-1,0,0]=>BlockFace::West,[1,0,0]=>BlockFace::East,_=>return};
 let at=std::array::from_fn(|i|e.block[i].saturating_add(e.face[i]));
 let Some(check)=stack(h,if lava{"equivalent:volcanite_amulet"}else{"equivalent:evertide_amulet"},1)else{return};
 if !l.is_loaded(h,at)||p.may_build(h)!=Some(true)||p.may_use_item_at(h,at,face,&check)!=Some(true){return}
 if !l.world_border(h).is_some_and(|r|at[0] as f64>=r[0]&&at[2] as f64>=r[1]&&(at[0] as f64)<r[2]&&(at[2] as f64)<r[3]){return}
 if !l.block_state(h,at).is_some_and(|s|matches!(s.block().id(h).as_str(),"minecraft:air"|"minecraft:cave_air"|"minecraft:void_air")){return}
 let fluid=if lava{"minecraft:lava"}else{"minecraft:water"};
 if let Some(wanted)=h.block_key(fluid).and_then(|k|h.block_state_default(k)){
  let _=l.set_block(h,at,wanted,BlockUpdateFlags::NEIGHBORS|BlockUpdateFlags::CLIENTS);
 }
}


pub(crate) fn ring_cast(h:&mut dyn ServerHost,p:PlayerRef,s:&ItemStack,kind:RingBolt)->bool{
 let full=s.item().id(h);
 if !allowed(h,p)||p.item_cooldown_percent(h,&full).unwrap_or(0.)>0.{return true}
 let dim=h.dimension().to_owned();
 let Some(now)=p.level(h).and_then(|l|l.game_time(h))else{return true};
 let Some(living)=h.living(p.entity())else{return true};
 let item=match kind{RingBolt::Snow=>"minecraft:snowball",RingBolt::Fire=>"minecraft:fire_charge",RingBolt::Wind=>"minecraft:wind_charge"};
 let Some(carrier)=stack(h,item,1).or_else(||stack(h,"minecraft:snowball",1))else{return true};
 let Ok(projectile_kind)=Identifier::parse("minecraft:snowball")else{return true};
 if shots().lock().map_or(true,|s|s.len()>=192){return true}
 if let Some(projectile)=h.spawn_projectile_from_rotation(living,&projectile_kind,&carrier,0.,1.5,1.){
  if !matches!(kind,RingBolt::Snow){let _=projectile.entity().set_no_gravity(h,true);}
  if let Ok(mut s)=shots().lock(){
   s.insert((dim,projectile.entity().id()),Bolt{owner:p.uuid(),entity:p.entity().id(),kind:Kind::Ring(kind,full.clone()),expires:now.saturating_add(80)});
  }
  let _=p.set_item_cooldown(h,&full,4);
 }
 true
}
fn ring_impact(h:&mut dyn ServerHost,p:PlayerRef,l:LevelRef,e:&ProjectileImpactEvent<'_>,shot:RingBolt,ring:&str){
 if matches!(shot,RingBolt::Snow){return}
 let Some((slot,s))=p.inventory_slots(h).unwrap_or_default().into_iter().find(|(i,s)|*i<36&&s.item().id(h)==ring)else{return};
 let entity=e.entity.and_then(|id|h.entity(id));
 let cost=match (shot,entity){
  (RingBolt::Fire,Some(_))=>32,
  (RingBolt::Wind,Some(_))=>64,
  (RingBolt::Wind,None)=>768,
  _=>0,
 };
 if entity.is_none()&&(!powers::within(h,l,e.block)||p.may_build(h)!=Some(true)||p.may_use_item_at(h,e.block,BlockFace::Up,&s)!=Some(true)){return}
 if let Some(t)=entity {
  if t==p.entity()||h.living(t).is_none(){return}
  if t.kind(h).is_some_and(|k|k.id(h)=="minecraft:player"){
   let Some(target)=t.uuid(h).and_then(|id|h.player(id))else{return};
   if p.can_harm(h,target)!=Some(true){return}
  }
 }
 if h.transaction(|h,_|crate::accessories::spend(h,p,slot,s.clone(),cost)).is_err(){return}
 match (shot,entity) {
  (RingBolt::Fire,Some(t))=>{
   let _=t.set_remaining_fire_ticks(h,100);
   let direct=h.entity(e.projectile);
   let _=t.hurt(h,"minecraft:in_fire",5.,direct,Some(p.entity()));
  }
  (RingBolt::Wind,Some(t))=>{
   let _=t.hurt(h,"minecraft:player_attack",1.,Some(p.entity()),Some(p.entity()));
   if let Some(start)=p.entity().position(h)&&let Some(at)=t.position(h){
    let dx=at[0]-start[0];let dz=at[2]-start[2];let d=dx.hypot(dz);
    if d>0.01{let _=t.set_velocity(h,[4.0*dx/d,0.8,4.0*dz/d]);}
   }
  }
  (RingBolt::Wind,None)=>{let _=l.strike_lightning(h,e.block.map(|x|f64::from(x)+0.5),false);}
  (RingBolt::Fire,None)=>{
   let impact=l.block_state(h,e.block).map(|b|b.block().id(h)).unwrap_or_default();
   match impact.as_str(){
    "minecraft:obsidian"=>{powers::replace_checked(h,l,p,&s,e.block,"minecraft:lava");}
    "minecraft:sand"=>{powers::replace_checked(h,l,p,&s,e.block,"minecraft:glass");}
    _=>{for x in -1..=1 {for y in -1..=1 {for z in -1..=1{
     powers::fire_at(h,l,p,&s,[e.block[0]+x,e.block[1]+y,e.block[2]+z]);
    }}}}
   }
  }
  _=>{}
 }
}
pub(crate) fn arrows(h:&mut dyn ServerHost,p:PlayerRef,i:u32,s:ItemStack,count:usize){
 let full=s.item().id(h);
 if p.item_cooldown_percent(h,&full).unwrap_or(0.)>0. {return}
 let player=p.entity();
 let (Some(start),Some(v),Some(now))=(player.eye_position(h),player.view_vector(h),p.level(h).and_then(|l|l.game_time(h)))else{return};
 let dim=h.dimension().to_owned();
 let raw=p.uuid().to_be_bytes();
 let owner=raw.chunks_exact(4).map(|quad|i32::from_be_bytes(quad.try_into().unwrap())).collect::<Vec<_>>();
 let price=emc("minecraft:arrow").map_or(14,|x|x.2);
 let free=shots().lock().map_or(0,|m|192usize.saturating_sub(m.len()));
 let mut emitted=0;
 for j in 0..count.min(free) {
  let Some(item)=p.inventory_slots(h).and_then(|inv|inv.into_iter().find(|(slot,item)|*slot==i&&item.item()==s.item())).map(|(_,item)|item)else{break};
  let yaw=if count==1{0.}else{(j as f64-4.5)*0.025};
  let (sin,cos)=yaw.sin_cos();
  let move_vec=[(v[0]*cos-v[2]*sin)*3.,v[1]*3.,(v[0]*sin+v[2]*cos)*3.];
  let at=std::array::from_fn(|axis|start[axis]+0.35*v[axis]);
  let arrow=h.transaction(|h,_|{
   crate::accessories::spend(h,p,i,item,price)?;
   let mut nbt=Compound::default();
   nbt.insert("Motion".into(),Tag::List(move_vec.into_iter().map(|f|Tag::Double(f.to_bits())).collect()));
   nbt.insert("Owner".into(),Tag::IntArray(owner.clone()));
   nbt.insert("pickup".into(),Tag::Byte(0));
   nbt.insert("HasBeenShot".into(),Tag::Byte(1));
   nbt.insert("damage".into(),Tag::Double(2_f64.to_bits()));
   h.summon(&dim,"minecraft:arrow",at,nbt).ok_or(())
  });
  let Ok(arrow)=arrow else{break};
  emitted+=1;
  if let Ok(mut m)=shots().lock(){m.insert((dim.clone(),arrow),Bolt{owner:p.uuid(),entity:player.id(),kind:Kind::Arrow,expires:now.saturating_add(100)});}
 }
 if emitted>0{let _=p.set_item_cooldown(h,&full,4);}
}
fn guide(h:&mut dyn ServerHost,a:EntityRef,owner:u32){
 let (Some(pos),Some(v),Some(l))=(a.position(h),a.velocity(h),h.level(h.dimension()))else{return};
 let speed=v.iter().map(|x|x*x).sum::<f64>().sqrt();
 if speed<0.4{return}
 let forward=v.map(|x|x/speed);
 let enemy=powers::nearby(h,l,pos,8.).into_iter().filter(|&e|e.id()!=owner&&powers::hostile(h,e)).filter_map(|e|{
  let q=e.eye_position(h).or_else(||e.position(h))?;
  let d: [f64;3]=std::array::from_fn(|i|q[i]-pos[i]);
  let len=d.iter().map(|x|x*x).sum::<f64>().sqrt();if len<0.1{return None}
  let unit=d.map(|x|x/len);
  let dot=unit.iter().zip(forward).map(|(x,y)|x*y).sum::<f64>();
  if dot<0.1||l.clip(h,pos,q,ClipBlock::Collider,ClipFluid::None).is_none_or(|hit|!hit.miss){return None}
  Some((unit,len))
 }).min_by(|a,b|a.1.total_cmp(&b.1));
 if let Some((target,_))=enemy{
  let turn:[f64;3]=std::array::from_fn(|i|forward[i]*0.75+target[i]*0.25);
  let len=turn.iter().map(|x|x*x).sum::<f64>().sqrt();if len>0.1 {let _=a.set_velocity(h,turn.map(|x|x*speed/len));}
 }
}
