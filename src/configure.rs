use super::*;
const FILTER:&str="equivalent:density_filter";
const WHITELIST:&str="equivalent:density_whitelist";
const SAMPLE:&str="equivalent:eye_sample";
const BUTTON:i32=49;
const MAX_FILTER:usize=9;
fn configured(h:&dyn Host,item:&ItemStack)->bool{
 matches!(item.item().id(h).as_str(),"equivalent:gem_of_eternal_density"|"equivalent:void_ring"|"equivalent:mercurial_eye")
}
fn eye(h:&dyn Host,item:&ItemStack)->bool{item.item().id(h)=="equivalent:mercurial_eye"}
fn members(item:&ItemStack)->Vec<String>{
 match gear::data(item).get(&FILTER.into()){
 Some(Tag::List(items))=>items.iter().filter_map(|x| match x{Tag::String(s)=>Some(s.to_string_lossy()),_=>None}).take(MAX_FILTER).collect(),
 _=>vec![]
 }
}
pub fn is_whitelist(item:&ItemStack)->bool{gear::number(item,WHITELIST)>0}
pub fn permits(item:&ItemStack,id:&str)->bool{
 let listed=members(item).iter().any(|s|s==id);
 listed==is_whitelist(item)
}
pub fn sample(item:&ItemStack)->Option<String>{match gear::data(item).get(&SAMPLE.into()){
 Some(Tag::String(s))=>Some(s.to_string_lossy()),_=>None
}}
#[derive(Clone)]
struct View{window:i32,slot:u32,item:ItemStack}
#[derive(Default)]pub struct Config(Mutex<BTreeMap<u128,View>>);
impl Config{
 fn show(&self,h:&mut dyn ServerHost,p:PlayerRef,mut view:View,new:bool)->bool{
  let mut top=vec![None;54];
  let eye=eye(h,&view.item);
  let title=if eye{"墨丘利之眼 · 建筑样品"}else{"以太密度 · 压缩筛选"};
  if eye{
   top[22]=sample(&view.item).and_then(|id|stack(h,&id,1)).or_else(||stack(h,"minecraft:paper",1).map(|s|decorate(s,"未选样品","点背包中的建筑方块设置，不消耗样品")));
   top[BUTTON as usize]=stack(h,"minecraft:barrier",1).map(|s|decorate(s,"清除样品","使用副手样品，或在创造模式下复制所指方块"));
  }else{
   for (i,id) in members(&view.item).into_iter().enumerate(){top[i]=stack(h,&id,1);}
   top[BUTTON as usize]=stack(h,"minecraft:book",1).map(|s|decorate(s,if gear::number(&view.item,WHITELIST)>0{"白名单：只压缩这些物品"}else{"黑名单：不压缩这些物品"},"点此切换。点背包物品加入，点列表移除。"));
   top[51]=stack(h,"minecraft:barrier",1).map(|s|decorate(s,"清空筛选词条","不会消耗任何物品"));
  }
  if new||h.menu_set_items(p.uuid(),view.window,top.clone()).is_err(){
   let Ok(Some(win))=h.open_menu(p.uuid(),6,Text::literal(title),top,MenuReplace::InPlace)else{return false};
   view.window=win;
  }
  if let Ok(mut views)=self.0.lock(){views.insert(p.uuid(),view);}
  true
 }
 pub fn open(&self,h:&mut dyn ServerHost,p:PlayerRef)->bool{
  if !allowed(h,p){return false}
  let Some((slot,item))=gear::held(h,p).filter(|(_,i)|configured(h,i))else{return false};
  self.show(h,p,View{window:-1,slot,item},true)
 }
 pub fn close(&self,id:u128,w:i32){
  if let Ok(mut v)=self.0.lock()&&v.get(&id).is_some_and(|v|v.window==w){v.remove(&id);}
 }
 pub fn click(&self,h:&mut dyn ServerHost,e:&MenuClickedEvent)->bool{
  let Some(mut view)=self.0.lock().ok().and_then(|v|v.get(&e.uuid).cloned()).filter(|v|v.window==e.window)else{return false};
  let Some(p)=h.player(e.uuid).filter(|p|allowed(h,*p))else{return true};
  if h.menu(e.uuid,e.window).is_none()||!matches!(e.mode,0|1)||!matches!(e.button,0|1){return true}
  let Some(inv)=p.inventory_slots(h)else{return true};
  let Some((_,base))=inv.iter().find(|(j,s)|*j==view.slot&&s.item().id(h)==view.item.item().id(h))else{h.close_menu(e.uuid);return true};
  if base.count()!=1{h.close_menu(e.uuid);return true}
  view.item=base.clone(); // retain newest charge, mode and other data
  let selected=inventory_slot(e.slot).and_then(|i|inv.iter().find(|(n,_)|*n==i)).map(|(_,s)|s.item().id(h));
  let mut meta=gear::data(base);
  if eye(h,base){
   if e.slot==BUTTON{meta.remove(&SAMPLE.into());}
   else if let Some(id)=selected.filter(|id|powers::eye_buildable(id)){meta.insert(SAMPLE.into(),string(&id));}
   else{return true}
  }else if e.slot==BUTTON{
   let value=i64::from(gear::number(base,WHITELIST)==0);
   meta.insert(WHITELIST.into(),Tag::Long(value));
  }else{
   let mut list=members(base);
   if e.slot==51{list.clear();}
   else if (e.slot as usize)<list.len(){list.remove(e.slot as usize);}
   else if let Some(id)=selected.filter(|id|emc(id).is_some()){
    if let Some(i)=list.iter().position(|s|s==&id){list.remove(i);}
    else if list.len()<MAX_FILTER{list.push(id);}
    else{say(h,p,"筛选名单已满");return true}
   }else{return true}
   meta.insert(FILTER.into(),Tag::List(list.iter().map(|s|string(s)).collect()));
  }
  if gear::apply(&mut view.item,meta)&&p.set_inventory_slot(h,view.slot,Some(view.item.clone())).is_ok(){self.show(h,p,view,false);}
  true
 }
}
