use super::*;
const COOK:&[(&str,&str)]=&[
 ("raw_iron","iron_ingot"),("iron_ore","iron_ingot"),("deepslate_iron_ore","iron_ingot"),
 ("raw_gold","gold_ingot"),("gold_ore","gold_ingot"),("deepslate_gold_ore","gold_ingot"),
 ("raw_copper","copper_ingot"),("copper_ore","copper_ingot"),("deepslate_copper_ore","copper_ingot"),
 ("nether_gold_ore","gold_ingot"),("ancient_debris","netherite_scrap"),
 ("coal_ore","coal"),("deepslate_coal_ore","coal"),("diamond_ore","diamond"),("deepslate_diamond_ore","diamond"),
 ("emerald_ore","emerald"),("deepslate_emerald_ore","emerald"),("redstone_ore","redstone"),("deepslate_redstone_ore","redstone"),
 ("lapis_ore","lapis_lazuli"),("deepslate_lapis_ore","lapis_lazuli"),("nether_quartz_ore","quartz"),
 ("sand","glass"),("red_sand","glass"),("cobblestone","stone"),("stone","smooth_stone"),("cobbled_deepslate","deepslate"),
 ("clay_ball","brick"),("clay","terracotta"),("netherrack","nether_brick"),("cactus","green_dye"),("sea_pickle","lime_dye"),
 ("potato","baked_potato"),("beef","cooked_beef"),("porkchop","cooked_porkchop"),("chicken","cooked_chicken"),("mutton","cooked_mutton"),
 ("rabbit","cooked_rabbit"),("cod","cooked_cod"),("salmon","cooked_salmon"),("kelp","dried_kelp"),("chorus_fruit","popped_chorus_fruit"),
 ("oak_log","charcoal"),("spruce_log","charcoal"),("birch_log","charcoal"),("jungle_log","charcoal"),("acacia_log","charcoal"),
 ("dark_oak_log","charcoal"),("mangrove_log","charcoal"),("cherry_log","charcoal")];
struct Smelt{stone:ItemKey,coal:[ItemKey;2],map:Vec<(ItemKey,ItemKey)>}
impl Smelt {
 fn evaluate(&self,g:&CraftingGrid)->Option<(ItemKey,usize,ItemStack)>{
  if g.width!=3||g.height!=3||g.cells.iter().any(Option::is_none){return None}
  for (i,cell) in g.cells.iter().enumerate(){
   let Some(stone)=cell.as_ref().filter(|s|s.item()==self.stone)else{continue};
   for (j,fuel) in g.cells.iter().enumerate(){
    if i==j||!fuel.as_ref().is_some_and(|s|self.coal.contains(&s.item())){continue}
    let rest=g.cells.iter().enumerate().filter(|(k,_)|*k!=i&&*k!=j).filter_map(|(_,s)|s.as_ref());
    let mut selected=None;let mut ok=true;
    for s in rest {
     if !plain(s)||has_cargo(s){ok=false;break}
     let Some((_,target))=self.map.iter().find(|(a,_)|*a==s.item())else{ok=false;break};
     if selected.is_some_and(|old|old!=*target){ok=false;break}selected=Some(*target);
    }
    if ok {return Some((selected?,i,preview(stone)))}
   }
  }
  None
 }
}
impl CraftingRecipeKind for Smelt{
 type Value=u8;
 fn codec(&self)->Option<CraftingRecipeCodec<u8>>{Some(CraftingRecipeCodec::wire())}
 fn decode(&self,_:&str)->Result<u8,String>{Ok(1)}
 fn write(&self,_:&u8)->Result<String,String>{Ok("{}".into())}
 fn matches(&self,_:&u8,g:CraftingGrid)->bool{self.evaluate(&g).is_some()}
 fn assemble(&self,_:&u8,g:CraftingGrid)->Option<ItemStack>{let (k,_,_)=self.evaluate(&g)?;ItemStack::new(k,7)}
 fn remaining_items(&self,_:&u8,g:CraftingGrid)->Option<Vec<Option<ItemStack>>>{
  let (_,i,s)=self.evaluate(&g)?;let mut out=vec![None;9];out[i]=Some(s);Some(out)
 }
}
struct Repair{dust:[ItemKey;3],damaged:Vec<(ItemKey,i64)>}
impl Repair {
 fn evaluate(&self,g:CraftingGrid)->Option<ItemStack>{
  let mut emc=0;let mut tool=None;
  for s in g.cells.into_iter().flatten(){
   if let Some(i)=self.dust.iter().position(|&k|k==s.item()){emc+=[1,8,208][i];}
   else if tool.is_none()&&s.is_damaged()&&s.count()==1{
    let q=self.damaged.iter().find(|(k,_)|*k==s.item())?.1;
    tool=Some((s,q));
   } else {return None}
  }
  let (mut s,q)=tool?;let repaired=emc/q;
  if repaired<=0{return None}
  s.set_damage(s.damage().saturating_sub(repaired as u32));Some(s)
 }
}
impl CraftingRecipeKind for Repair{
 type Value=u8;
 fn codec(&self)->Option<CraftingRecipeCodec<u8>>{Some(CraftingRecipeCodec::wire())}
 fn decode(&self,_:&str)->Result<u8,String>{Ok(1)}
 fn write(&self,_:&u8)->Result<String,String>{Ok("{}".into())}
 fn matches(&self,_:&u8,g:CraftingGrid)->bool{self.evaluate(g).is_some()}
 fn assemble(&self,_:&u8,g:CraftingGrid)->Option<ItemStack>{self.evaluate(g)}
}
pub fn register(r:&mut dyn Registrar) {
 let stone=r.item_key("equivalent:philosophers_stone");
 let coal=[r.item_key("minecraft:coal"),r.item_key("minecraft:charcoal")];
 let map=COOK.iter().map(|(a,b)|(r.item_key(&format!("minecraft:{a}")),r.item_key(&format!("minecraft:{b}")))).collect();
 r.register_crafting_recipe_serializer("equivalent:philo_stone_smelting",Smelt{stone,coal,map});
 let dust=["low","medium","high"].map(|d|r.item_key(&format!("equivalent:{d}_covalence_dust")));
 let mut damaged=Vec::new();
 for (tier,durability) in [("wooden",59),("stone",131),("iron",250),("golden",32),("diamond",1561),("netherite",2031)]{
  for part in ["axe","pickaxe","shovel","hoe","sword"]{
   let name=format!("minecraft:{tier}_{part}");
   if let Some((_,_,v))=emc(&name){damaged.push((r.item_key(&name),(v/durability).max(1)));}
  }
 }
 for (tier,base) in [("leather",5),("chainmail",15),("iron",15),("golden",7),("diamond",33),("netherite",37)]{
  for (part,count) in [("helmet",11),("chestplate",16),("leggings",15),("boots",13)]{
   let name=format!("minecraft:{tier}_{part}");
   if let Some((_,_,v))=emc(&name){damaged.push((r.item_key(&name),(v/(base*count)).max(1)));}
  }
 }
 for (item,durability) in [("bow",384),("crossbow",465),("shears",238),("shield",336),("flint_and_steel",64),("fishing_rod",64),("carrot_on_a_stick",25),("warped_fungus_on_a_stick",100),("elytra",432),("trident",250)]{
  let name=format!("minecraft:{item}");
  if let Some((_,_,v))=emc(&name){damaged.push((r.item_key(&name),(v/durability).max(1)));}
 }
 r.register_crafting_recipe_serializer("equivalent:covalence_repair",Repair{dust,damaged});
}
