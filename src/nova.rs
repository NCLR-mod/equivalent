use super::*;
const NAMES:[&str;2]=["nova_catalyst","nova_cataclysm"];
fn tier(id:&str)->Option<usize>{NAMES.iter().position(|x|id.strip_prefix("equivalent:")==Some(*x))}
fn due(nbt:&Compound)->Option<i64>{match nbt.get(&"eq_fuse_until".into()){Some(Tag::Long(t))=>Some(*t),_=>None}}
pub fn register(r:&mut dyn Registrar){
 for n in NAMES{
  let key=r.block_entity_type(n).blocks(&[n]).build();
  r.block_entity_part(&key,Nova).expect("registered Nova block");
 }
}
pub fn click(h:&mut dyn ServerHost,p:PlayerRef,e:&BlockClick<'_>)->bool{
 if !allowed(h,p)||e.hand!=Hand::Main||p.may_build(h)!=Some(true){return false}
 let Some(s)=e.stack else{return false};
 let fire=s.item().id(h);
 if !matches!(fire.as_str(),"minecraft:flint_and_steel"|"minecraft:fire_charge"){return false}
 let Some(l)=p.level(h)else{return false};
 if !l.block_state(h,e.pos).is_some_and(|b|tier(&b.block().id(h)).is_some()){return false}
 let Some(be)=h.block_entity(l,e.pos)else{return true};
 if be.data(h).and_then(|n|due(&n)).is_some(){return true}
 let Some(now)=l.game_time(h)else{return true};
 let Some((slot,mut item))=gear::held(h,p).filter(|(_,it)|it==s)else{return true};
 let _=h.transaction(|h,_|{
  let out=if fire=="minecraft:fire_charge"{item.shrink(1)}else{
   let next=item.damage().saturating_add(1);
   if next>=h.max_damage(item.item()).ok_or(())? {None}else{item.set_damage(next);Some(item)}
  };
  p.set_inventory_slot(h,slot,out).map_err(|_|())?;
  let mut data=Compound::default();data.insert("eq_fuse_until".into(),Tag::Long(now.saturating_add(60)));
  if be.merge_data(h,data).ok()!=Some(true){return Err(())}Ok(())
 });
 true
}
struct Nova;
#[mod_api::horizon_part] impl BlockPart for Nova {}
#[mod_api::horizon_part]
impl BlockEntityPart for Nova{
 fn block_entity_ticks(&self,_:&dyn Host,e:&mut BlockEntityTicksEvent<'_>){e.ticks=true;}
 fn block_entity_tick(&self,h:&mut dyn ServerHost,e:&mut BlockEntityTickEvent<'_>){
  *e.reply=BlockEntityTickReply::Unchanged;
  let Some(t)=tier(e.entity.id())else{return};let Some(l)=h.level(h.dimension())else{return};
  let Some(now)=l.game_time(h)else{return};
  if let Some(at)=due(&e.entity.nbt){
   if now<at{return}
   let pos=e.pos;
   let Some(air)=h.block_key("minecraft:air").and_then(|k|h.block_state_default(k))else{return};
   let _=l.set_block(h,pos,air,BlockUpdateFlags::NEIGHBORS|BlockUpdateFlags::CLIENTS|BlockUpdateFlags::SKIP_BLOCK_ENTITY_SIDE_EFFECTS);
   if l.block_state(h,pos)!=Some(air){return}
   let _=l.explode(h,None,pos.map(|x|f64::from(x)+0.5),[8.,14.][t],false,ExplosionInteraction::Tnt,ExplosionSettings::default());
  }else if now%2==0 && l.has_neighbor_signal(h,e.pos){
   e.entity.nbt.insert("eq_fuse_until".into(),Tag::Long(now.saturating_add(60)));
   *e.reply=BlockEntityTickReply::Changed;
  }
 }
}
