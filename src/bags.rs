use super::*;
const KEY:&str="equivalent:alch_bags_v1";
const CAP:usize=104;
const GRID:usize=45;
const COLORS:[&str;16]=["white","orange","magenta","light_blue","yellow","lime","pink","gray","light_gray","cyan","purple","blue","brown","green","red","black"];
const LABELS:[&str;16]=["白","橙","品红","淡蓝","黄","黄绿","粉红","灰","淡灰","青","紫","蓝","棕","绿","红","黑"];
fn color(h:&dyn Host,i:&ItemStack)->Option<usize>{
 let id=i.item().id(h);let c=id.strip_prefix("equivalent:")?.strip_suffix("_alchemical_bag")?;
 COLORS.iter().position(|x|x==&c)
}
pub fn lookup(h:&dyn Host,s:&ItemStack)->bool{color(h,s).is_some()}
/// The bag colour `name` names, case-insensitively, for the `showbag` command.
pub fn color_named(name:&str)->Option<usize>{COLORS.iter().position(|c|c.eq_ignore_ascii_case(name.trim()))}
#[derive(Clone)]
struct View{bag:usize, page:usize, dim:String, window:i32}
#[derive(Default)]
pub struct Bags(Mutex<BTreeMap<u128,View>>);
fn slots(h:&dyn Host,data:&Compound,c:usize)->Result<Vec<Option<ItemStack>>,()>{
 let mut out=vec![None;CAP];
 if let Some(Tag::Compound(x))=data.get(&COLORS[c].into()){
  for (k,v) in x.iter(){
   let i=k.to_string_lossy().parse::<usize>().map_err(|_|())?;
   let Some(slot)=out.get_mut(i)else{return Err(())};
   let Tag::Compound(c)=v else{return Err(())};
   *slot=Some(ItemStack::from_nbt(h,c).ok_or(())?);
  }
 }
 Ok(out)
}
fn read(h:&dyn Host,p:PlayerRef)->Result<(Compound,Compound,Compound),()>{
 let root=p.persistent_data(h).ok_or(())?;
 let player=cmp(&root,"PlayerPersisted").unwrap_or_default();
 let bags=cmp(&player,KEY).unwrap_or_default();
 Ok((root,player,bags))
}
pub fn has_contents(h:&dyn Host,p:PlayerRef,stack:&ItemStack)->Result<bool,&'static str>{
 let Some(color)=color(h,stack)else{return Ok(false)};
 let (_,_,bags)=read(h,p).map_err(|_|"无法读取炼金袋库存，未成交")?;
 match bags.get(&COLORS[color].into()){
  Some(Tag::Compound(raw))=>Ok(!raw.is_empty()),
  None=>Ok(false),
  _=>Err("无法读取炼金袋库存，未成交"),
 }
}
fn write(h:&mut dyn ServerHost,p:PlayerRef,c:usize,store:&[Option<ItemStack>],mut root:Compound,mut player:Compound,mut bags:Compound)->Result<(),()>{
 let mut raw=Compound::default();
 let mut baggage=0usize;
 for (i,s) in store.iter().enumerate(){if let Some(s)=s{
  let encoded=s.to_nbt(h).ok_or(())?;
  // Reject unwieldy nested cargo so a bag cannot overgrow the player save.
  let sz=format!("{encoded:?}").len();baggage=baggage.saturating_add(sz);
  if baggage>160_000{return Err(())}
  raw.insert(i.to_string().as_str().into(),Tag::Compound(encoded));
 }}
 bags.insert(COLORS[c].into(),Tag::Compound(raw));player.insert(KEY.into(),Tag::Compound(bags));
 root.insert("PlayerPersisted".into(),Tag::Compound(player));
 p.set_persistent_data(h,root).map_err(|_|())
}
impl Bags{
 fn show(&self,h:&mut dyn ServerHost,p:PlayerRef,mut v:View,replace:bool)->Result<(),()>{
  let (_,_,bags)=read(h,p)?;
  let saved=slots(h,&bags,v.bag)?;
  let mut icons=vec![None;54];
  for (i,old) in saved.iter().skip(v.page*GRID).take(GRID).enumerate(){
   if let Some(s)=old{icons[i]=Some(s.clone());}
  }
  for (i,id,title) in [
   (45,"minecraft:arrow","上一页"),(49,"minecraft:book","左键整组，右键一个｜点背包存入，点上方取出"),(53,"minecraft:arrow","下一页")
  ]{icons[i]=stack(h,id,1).map(|s|decorate(s,title,""));}
  if replace || h.menu_set_items(p.uuid(),v.window,icons.clone()).is_err(){
   let text=Text::literal(format!("{}色炼金术士袋 {} / 3",LABELS[v.bag],v.page+1));
   let Ok(Some(w))=h.open_menu(p.uuid(),6,text,icons,MenuReplace::InPlace)else{return Err(())};
   v.window=w;
  }
  if let Ok(mut a)=self.0.lock(){a.insert(p.uuid(),v);}
  Ok(())
 }
 pub fn open(&self,h:&mut dyn ServerHost,p:PlayerRef,s:&ItemStack)->bool{
  let Some(bag)=color(h,s)else{return false}; 
  if let Some(dim)=p.dimension(h).filter(|_|allowed(h,p)){
   let v=View{bag,page:0,dim:dim.to_string(),window:-1};
   if self.show(h,p,v,true).is_err(){say(h,p,"炼金术士袋暂时无法读取，原物品未更改");}
  }
  true
 }
 pub fn close(&self,id:u128,window:i32){if let Ok(mut v)=self.0.lock() && v.get(&id).is_some_and(|v|v.window==window){v.remove(&id);}}
 pub fn click(&self,h:&mut dyn ServerHost,e:&MenuClickedEvent)->bool{
  let Some(mut v)=self.0.lock().ok().and_then(|a|a.get(&e.uuid).cloned()).filter(|v|v.window==e.window)else{return false};
  let Some(p)=h.player(e.uuid)else{return true};
  if h.menu(e.uuid,e.window).is_none(){return true}
  if !allowed(h,p)||p.dimension(h).is_none_or(|d|d.to_string()!=v.dim)||
    !p.inventory_slots(h).is_some_and(|a|a.iter().any(|(_,s)|color(h,s)==Some(v.bag))){
   h.close_menu(e.uuid);return true;
  }
  if !matches!(e.mode,0|1)||!matches!(e.button,0|1){return true}
  if (e.slot==45&&v.page>0)||(e.slot==53&&v.page<2){
   if e.slot==45{v.page-=1}else{v.page+=1}
   let _=self.show(h,p,v,true);return true;
  }
  let result=h.transaction(|h,_|{
   let (root,player,bags)=read(h,p)?;
   let mut bag=slots(h,&bags,v.bag)?;
   let inv=p.inventory_slots(h).ok_or(())?;
   if let Some(from)=inventory_slot(e.slot){
    let (_,s)=inv.into_iter().find(|(i,_)|*i==from).ok_or(())?;
    if color(h,&s).is_some()||has_cargo(&s){return Err(())}
    let max=h.max_stack_size(s.item()).ok_or(())?;
    let mut left=if e.button==1{1}else{s.count()};
    let n=left;
    for to in bag.iter_mut().filter(|t|t.as_ref().is_some_and(|a|a.is_stackable_with(&s))){
     if let Some(a)=to && left>0{
      let move_count=left.min(max.saturating_sub(a.count()));if move_count>0{a.grow(move_count).map_err(|_|())?;left-=move_count;}
     }
    }
    for to in bag.iter_mut().filter(|t|t.is_none()){
     if left==0{break}
     let take=left.min(max);if take==0{return Err(())}
     let mut copy=s.clone();copy.set_count(take).map_err(|_|())?;
     *to=Some(copy);left-=take;
    }
    if left==n{return Err(())}
    p.set_inventory_slot(h,from,s.shrink(n-left)).map_err(|_|())?;
   }else if (0..GRID as i32).contains(&e.slot) {
    let i=v.page*GRID+e.slot as usize;
    let s=bag.get(i).and_then(Option::as_ref).cloned().ok_or(())?;
    let max=h.max_stack_size(s.item()).ok_or(())?;
    let mut left=if e.button==1{1}else{s.count()};let n=left;
    let mut slots:[Option<ItemStack>;36]=std::array::from_fn(|_|None);
    for (i,t) in inv{if let Some(slot)=slots.get_mut(i as usize){*slot=Some(t);}}
    for (i,to) in slots.iter_mut().enumerate(){
     if left==0{break}
     if let Some(a)=to && a.is_stackable_with(&s){
      let add=left.min(max.saturating_sub(a.count()));
      if add>0{a.grow(add).map_err(|_|())?;p.set_inventory_slot(h,i as u32,Some(a.clone())).map_err(|_|())?;left-=add;}
     }
    }
    for (i,to) in slots.iter().enumerate(){if left==0{break}if to.is_none(){
     let add=left.min(max);if add==0{return Err(())}
     let mut copy=s.clone();copy.set_count(add).map_err(|_|())?;
     p.set_inventory_slot(h,i as u32,Some(copy)).map_err(|_|())?;left-=add;
    }}
    if left==n{return Err(())}
    bag[i]=s.shrink(n-left);
   }else{return Err(())}
   write(h,p,v.bag,&bag,root,player,bags)
  });
  if result.is_ok(){let _=self.show(h,p,v,false);}else{say(h,p,"袋子或背包空间不足，或不能放入这种物品");}
  true
 }
}

/// Read-only bag previews opened by `/emc showbag`: (viewer, window) -> what was shown.
fn previews()->&'static Mutex<BTreeMap<(u128,i32),Vec<Option<ItemStack>>>>{
 static PREVIEWS:OnceLock<Mutex<BTreeMap<(u128,i32),Vec<Option<ItemStack>>>>> = OnceLock::new();
 PREVIEWS.get_or_init(Default::default)
}
/// Open a read-only view of `target`'s bag for `viewer`. The host caps a menu at
/// six rows, so the first 54 of the 104 slots are shown.
pub fn show(h:&mut dyn ServerHost,viewer:u128,bag:usize,target:PlayerRef)->bool{
 let Ok((_,_,bags))=read(h,target)else{return false};
 let Ok(saved)=slots(h,&bags,bag)else{return false};
 let mut icons:Vec<Option<ItemStack>>=saved.into_iter().take(54).collect();
 icons.resize(54,None);
 let name=target.name(h).unwrap_or_default();
 let text=Text::literal(format!("{}色炼金术士袋 · {} 的只读预览",LABELS[bag],name));
 let Ok(Some(window))=h.open_menu(viewer,6,text,icons.clone(),MenuReplace::InPlace)else{return false};
 if let Ok(mut m)=previews().lock(){m.insert((viewer,window),icons);}
 true
}
/// Undo a click in a read-only preview by writing the snapshot back.
pub fn restore(h:&mut dyn ServerHost,uuid:u128,window:i32)->bool{
 let Ok(mut m)=previews().lock()else{return false};
 let Some(snapshot)=m.get(&(uuid,window)).cloned()else{return false};
 if h.menu(uuid,window).is_none(){m.remove(&(uuid,window));return true}
 let _=h.menu_set_items(uuid,window,snapshot);
 true
}
/// Drop a preview once its window closes.
pub fn forget(uuid:u128,window:i32){if let Ok(mut m)=previews().lock(){m.remove(&(uuid,window));}}
