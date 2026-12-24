use super::*;
const STONE:&str="equivalent:philosophers_stone";
const BUTTONS:[i32;9]=[12,13,14,21,22,23,30,31,32];
const RESULT:i32=25;
const CLEAR:i32=49;
#[derive(Clone)]struct Work{selection:Option<(u32,ItemStack)>,slots:[Option<(u32,ItemStack)>;9],window:i32}
#[derive(Default)]pub struct Bench(Mutex<BTreeMap<u128,Work>>);
fn match_recipe(h:&dyn Host,p:PlayerRef,w:&Work)->Option<RecipeMatch>{
 let l=p.level(h)?;
 let cells=w.slots.iter().map(|s|s.as_ref().map(|(_,a)|preview(a))).collect();
 l.recipe_for(h,&Identifier::parse("minecraft:crafting").ok()?,&RecipeInput::Crafting{width:3,height:3,slots:cells}).ok().flatten()
}
fn possesses(h:&dyn Host,p:PlayerRef)->bool {p.inventory_slots(h).is_some_and(|s|s.iter().any(|(_,it)|it.item().id(h)==STONE))}
fn crafting(h:&mut dyn ServerHost,p:PlayerRef,w:&Work)->Result<(),()>{
 h.transaction(|h,_|{
  let mut inv:[Option<ItemStack>;36]=std::array::from_fn(|_|None);
  for (i,s) in p.inventory_slots(h).ok_or(())?{if let Some(i)=inv.get_mut(i as usize){*i=Some(s);}}
  let initial=inv.clone();
  let mut used=BTreeMap::<u32,u32>::new();
  for (slot,expected) in w.slots.iter().flatten(){
   let item=inv.get(*slot as usize).and_then(Option::as_ref).ok_or(())?;
   if item!=expected{return Err(())}
   let q=used.entry(*slot).or_default();*q+=1;if *q>item.count(){return Err(())}
  }
  let matched=match_recipe(h,p,w).ok_or(())?;
  for (slot,n) in used{inv[slot as usize]=inv[slot as usize].take().and_then(|s|s.shrink(n));}
  // Use the engine's match, including dynamic result components and returned catalysts.
  for s in matched.remainders.into_iter().flatten().chain([matched.output]){
   let max=h.max_stack_size(s.item()).ok_or(())?;
   let plan=plan_fill(&inv,&s,max,s.count()).ok_or(())?;
   for (i,s) in plan{inv[i as usize]=Some(s);}
  }
  for (i,(a,b)) in inv.into_iter().zip(initial).enumerate(){if a!=b{p.set_inventory_slot(h,i as u32,a).map_err(|_|())?;}}
  Ok(())
 })
}
impl Bench {
 fn show(&self,h:&mut dyn ServerHost,p:PlayerRef,mut w:Work,new:bool){
  let mut top=vec![None;54];
  for (slot,item) in BUTTONS.into_iter().zip(&w.slots){top[slot as usize]=item.as_ref().map(|(_,s)|preview(s));}
  top[10]=w.selection.as_ref().map(|(_,s)|preview(s));
  top[CLEAR as usize]=stack(h,"minecraft:barrier",1).map(|s|decorate(s,"清空合成格","不消耗背包材料"));
  top[RESULT as usize]=match_recipe(h,p,&w).map(|r|r.output)
   .or_else(||stack(h,"minecraft:crafting_table",1).map(|s|decorate(s,"合成结果","先点背包，再点合成格。点结果制作。")));
  if new||h.menu_set_items(p.uuid(),w.window,top.clone()).is_err(){
   let Ok(Some(win))=h.open_menu(p.uuid(),6,Text::literal("贤者之石 · 便携合成"),top,MenuReplace::InPlace)else{return};
   w.window=win;
  }
  if let Ok(mut views)=self.0.lock(){views.insert(p.uuid(),w);}
 }
 pub fn open(&self,h:&mut dyn ServerHost,p:PlayerRef)->bool{
  if !allowed(h,p)||gear::held(h,p).is_none_or(|(_,s)|s.item().id(h)!=STONE){return false}
  self.show(h,p,Work{selection:None,slots:std::array::from_fn(|_|None),window:-1},true);
  true
 }
 pub fn close(&self,uuid:u128,window:i32){if let Ok(mut state)=self.0.lock()&&state.get(&uuid).is_some_and(|w|w.window==window){state.remove(&uuid);}}
 pub fn click(&self,h:&mut dyn ServerHost,e:&MenuClickedEvent)->bool{
  let Some(mut w)=self.0.lock().ok().and_then(|b|b.get(&e.uuid).cloned()).filter(|w|w.window==e.window)else{return false};
  let Some(p)=h.player(e.uuid)else{return true};
  if h.menu(e.uuid,e.window).is_none(){return true}
  if !allowed(h,p)||!possesses(h,p){h.close_menu(e.uuid);return true}
  if !matches!(e.mode,0|1)||!matches!(e.button,0|1){return true}
  if e.slot==CLEAR{
   w.selection=None;w.slots.fill(None);
  }else if e.slot==RESULT {
   if crafting(h,p,&w).is_ok(){w.selection=None;w.slots.fill(None);}
   else{say(h,p,"材料已变动、配方无效或背包已满，没有消耗物品");}
  }else if let Some(i)=BUTTONS.iter().position(|x|x==&e.slot){
   w.slots[i]=if e.button==1{None}else{w.selection.clone()};
  }else if let Some(i)=inventory_slot(e.slot){
   w.selection=p.inventory_slots(h).and_then(|s|s.into_iter().find(|(j,_)|*j==i));
  }else{return true}
  self.show(h,p,w,false);true
 }
}
