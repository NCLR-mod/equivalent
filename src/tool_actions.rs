use super::*;
use gear::{Kind,Tool};
pub fn face_axis(face:[i32;3])->Option<usize>{
 if face.iter().all(|v|(-1..=1).contains(v))&&face.iter().map(|v|v.abs()).sum::<i32>()==1{face.iter().position(|v|*v!=0)}else{None}
}
pub fn bounds(pos:[i32;3],minus:[i32;3],plus:[i32;3])->Vec<[i32;3]>{
 let low:[i32;3]=std::array::from_fn(|i|pos[i].saturating_sub(minus[i]));
 let high:[i32;3]=std::array::from_fn(|i|pos[i].saturating_add(plus[i]));
 (low[0]..=high[0]).flat_map(|x|(low[1]..=high[1]).flat_map(move|y|(low[2]..=high[2]).map(move|z|[x,y,z]))).collect()
}
pub fn deep(pos:[i32;3],face:[i32;3],r:i32)->Vec<[i32;3]>{
 let Some(a)=face_axis(face)else{return vec![pos]};
 let mut min=[r;3];let mut max=[r;3];
 if face[a]>0{max[a]=0;}else{min[a]=0;}
 bounds(pos,min,max)
}
fn flat(pos:[i32;3],r:i32)->Vec<[i32;3]>{bounds(pos,[r,0,r],[r,0,r])}
pub fn is_ore(h:&dyn Host,k:BlockKey)->bool{
 h.block_in_tag(k,"c:ores")==Some(true)||h.block_in_tag(k,"forge:ores")==Some(true)||
 k.id(h).starts_with("minecraft:")&&k.id(h).ends_with("_ore")
}
fn mapped(h:&dyn Host,old:BlockState,t:Kind)->Option<BlockState>{
 let id=old.block().id(h);
 let n=id.strip_prefix("minecraft:")?;
 let mut axis=false;
 let to=match t {
  Kind::Hoe|Kind::Katar if matches!(n,"dirt"|"grass_block"|"dirt_path"|"coarse_dirt"|"rooted_dirt")=>{
   if n=="coarse_dirt"||n=="rooted_dirt"{"dirt".to_owned()}else{"farmland".to_owned()}
  }
  Kind::Shovel|Kind::Star if matches!(n,"campfire"|"soul_campfire")=>{
   return old.with(&h.block_states(),"lit","false").ok().filter(|s|s!=&old);
  }
  Kind::Shovel|Kind::Star if matches!(n,"dirt"|"grass_block"|"coarse_dirt"|"podzol"|"mycelium"|"rooted_dirt")=>"dirt_path".to_owned(),
  Kind::Axe|Kind::Katar if !n.starts_with("stripped_")&&["_log","_wood","_stem","_hyphae","bamboo_block"].iter().any(|s|n.ends_with(s))=>{
   axis=true;format!("stripped_{n}")
  }
  Kind::Axe|Kind::Katar if n.contains("copper")=>{
   if let Some(x)=n.strip_prefix("waxed_"){x.to_owned()}
   else if let Some(x)=n.strip_prefix("oxidized_"){format!("weathered_{x}")}
   else if let Some(x)=n.strip_prefix("weathered_"){format!("exposed_{x}")}
   else if let Some(x)=n.strip_prefix("exposed_"){if x=="copper"{"copper_block".to_owned()}else{x.to_owned()}}
   else{return None}
  }
  _=>return None,
 };
 let mut out=h.block_state_default(h.block_key(&format!("minecraft:{to}"))?)?;
 // Keep axis, facing, half, shape, waterlogging and slab type if present.
 for k in if axis{&["axis"][..]}else{&["axis","facing","half","shape","waterlogged","type","open","powered","hinge","part","lit"][..]}{
  if let Some(v)=old.property(&h.block_states(),k).ok().flatten()&&let Ok(x)=out.with(&h.block_states(),k,&v){out=x;}
 }
 Some(out)
}
fn as_face(v:[i32;3])->Option<BlockFace>{
 Some(match v{[0,-1,0]=>BlockFace::Down,[0,1,0]=>BlockFace::Up,[0,0,-1]=>BlockFace::North,[0,0,1]=>BlockFace::South,[-1,0,0]=>BlockFace::West,[1,0,0]=>BlockFace::East,_=>return None})
}
fn transformed(h:&mut dyn ServerHost,p:PlayerRef,l:LevelRef,e:&UseOnEvent<'_>,k:Kind,c:i32,base:BlockState)->bool{
 if e.face==[0,-1,0]&&matches!(k,Kind::Hoe|Kind::Katar|Kind::Shovel|Kind::Star){return false}
 let Some(face)=as_face(e.face)else{return false};
 let Some(dest)=mapped(h,base,k)else{return false};
 let vertical=matches!(k,Kind::Axe)||matches!(k,Kind::Katar)&&dest.block().id(h).starts_with("minecraft:stripped_");
 let area=if vertical{bounds(e.pos,[c,c,c],[c,c,c])}else{flat(e.pos,c)};
 let mut changed=false;
 for q in area{
  if !l.is_loaded(h,q)||p.may_use_item_at(h,q,face,e.stack)!=Some(true)||h.block_entity(l,q).is_some(){continue}
  let Some(st)=l.block_state(h,q)else{continue};
  let updated=if q==e.pos{dest}else if st.block()==base.block(){
   let Some(v)=mapped(h,st,k)else{continue};v
  }else{continue};
  if matches!(updated.block().id(h).as_str(),"minecraft:farmland"|"minecraft:dirt_path")&&
   !l.block_state(h,[q[0],q[1].saturating_add(1),q[2]]).is_some_and(|v|air(v.block().id(h))){continue}
  if l.set_block(h,q,updated,BlockUpdateFlags::NEIGHBORS|BlockUpdateFlags::CLIENTS).ok()==Some(true){changed=true;}
 }
 if changed{
  let event=match k{Kind::Axe=>"minecraft:item.axe.strip",Kind::Shovel|Kind::Star=>"minecraft:item.shovel.flatten",_=>"minecraft:item.hoe.till"};
  let _=l.play_sound(h,event,e.pos.map(|a|f64::from(a)+0.5),SoundSource::Players,1.,1.);
 }
 changed
}
fn air(id:String)->bool{matches!(id.as_str(),"minecraft:air"|"minecraft:cave_air"|"minecraft:void_air")}
pub fn on_block(state:&Mutex<gear::State>,h:&mut dyn ServerHost,e:&mut UseOnEvent<'_>)->Option<InteractionResult>{
 if e.hand!=Hand::Main{return None}
 let p=h.player(e.player)?;
 if !matches!(p.game_mode(h),Some(GameMode::Survival|GameMode::Creative))||p.may_build(h)!=Some(true){return None}
 let t=gear::tool(&e.stack.item().id(h))?;
 let c=gear::charge(t,e.stack);
 let l=p.level(h)?;let base=l.block_state(h,e.pos)?;
 let changed=match t.kind{
  Kind::Hoe|Kind::Axe|Kind::Katar|Kind::Shovel|Kind::Star=>transformed(h,p,l,e,t.kind,c,base)||
   match t.kind{
    Kind::Axe|Kind::Katar if c>0&&(h.block_in_tag(base.block(),"minecraft:logs")==Some(true)||h.block_in_tag(base.block(),"minecraft:leaves")==Some(true))=>tag_cut(state,h,p,l,e,t,c,base),
    Kind::Shovel|Kind::Star if c>0=>{
     let v=if t.kind==Kind::Star&&p.entity().is_shift_key_down(h)==Some(true){deep(e.pos,e.face,c)}else{flat(e.pos,c)};
     gear::queue_area(state,p,l,e.stack.clone(),t,e.pos,v,gear::Target::Tool)
    }
    _=>false,
   },
  Kind::Pick if is_ore(h,base.block())=>{
   gear::queue_area(state,p,l,e.stack.clone(),t,e.pos,deep(e.pos,e.face,c),gear::Target::Vein(base.block()))
  }
  Kind::Hammer if c>0=>gear::queue_area(state,p,l,e.stack.clone(),t,e.pos,deep(e.pos,e.face,c),gear::Target::Tool),
  Kind::Shears if c>0&&h.block_in_tag(base.block(),"minecraft:leaves")==Some(true)=>tag_cut(state,h,p,l,e,t,c,base),
  _=>false,
 };
 changed.then_some(InteractionResult::SuccessServer)
}
fn tag_cut(state:&Mutex<gear::State>,h:&dyn Host,p:PlayerRef,l:LevelRef,e:&UseOnEvent<'_>,t:Tool,c:i32,base:BlockState)->bool{
 let Some(at)=p.entity().position(h)else{return false};
 let origin=at.map(|v|v.floor() as i32);
 let tag=if h.block_in_tag(base.block(),"minecraft:leaves")==Some(true){"minecraft:leaves"}else{"minecraft:logs"};
 let d=[c*5,c*10,c*5];
 gear::queue_area(state,p,l,e.stack.clone(),t,origin,bounds(origin,d,d),gear::Target::Tag(tag))
}
pub fn on_air(state:&Mutex<gear::State>,h:&mut dyn ServerHost,p:PlayerRef,s:&ItemStack)->bool{
 let Some(t)=gear::tool(&s.item().id(h))else{return false};
 if !matches!(p.game_mode(h),Some(GameMode::Survival|GameMode::Creative))||p.may_build(h)!=Some(true){return false}
 let c=gear::charge(t,s);
 let (Some(l),Some(at))=(p.level(h),p.entity().position(h))else{return false};
 if matches!(t.kind,Kind::Pick|Kind::Star){
  let origin=at.map(|v|v.floor()as i32);let radius=c+3;
  return gear::queue_area(state,p,l,s.clone(),t,origin,bounds(origin,[radius;3],[radius;3]),gear::Target::VeinScan)
 }
 if !matches!(t.kind,Kind::Shears|Kind::Katar){return false}
 shear(h,l,at,c)
}
fn shear(h:&mut dyn ServerHost,l:LevelRef,at:[f64;3],c:i32)->bool{
 let r=f64::from(1i32<<(2+c));
 let (min,max)=(std::array::from_fn(|i|at[i]-if i==1{r/2.}else{r}),std::array::from_fn(|i|at[i]+if i==1{r/2.+2.}else{r}));
 let Some(entities)=l.entities_in(h,min,max)else{return false};
 let mut success=false;
 for ent in entities.into_iter().filter(|e|e.kind(h).is_some_and(|k|k.id(h)=="minecraft:sheep")).collect::<Vec<_>>(){
  let Some(pos)=ent.position(h)else{continue};
  let Some(nbt)=ent.nbt(h)else{continue};
  if nbt.get(&"Sheared".into())==Some(&Tag::Byte(1))||matches!(nbt.get(&"Age".into()),Some(Tag::Int(a))if *a<0){continue}
  let colors=["white","orange","magenta","light_blue","yellow","lime","pink","gray","light_gray","cyan","purple","blue","brown","green","red","black"];
  let color=match nbt.get(&"Color".into()){Some(Tag::Byte(n))=>colors[(*n).clamp(0,15) as usize],_=>colors[0]};
  let count=1+(ent.id()+l.game_time(h).unwrap_or(0) as u32)%3;
  let Some(wool)=stack(h,&format!("minecraft:{color}_wool"),count)else{continue};
  if h.transaction(|h,_|{
   let mut patch=Compound::default();patch.insert("Sheared".into(),Tag::Byte(1));
   if !ent.merge_nbt(h,patch){return Err(())}
   l.spawn_item(h,pos[0],pos[1],pos[2],wool,10).ok().flatten().ok_or(())?;
   Ok::<(),()>(())
  }).is_ok(){success=true;}
 }
 if success{let _=l.play_sound(h,"minecraft:entity.sheep.shear",at,SoundSource::Players,1.,1.);}
 success
}
