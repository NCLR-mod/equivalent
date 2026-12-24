//! Behavior ported against the authorized ProjectE 1.19.2 PE1.0.1B armor classes.
use mod_api::*;
use std::{collections::{BTreeMap,BTreeSet},sync::Mutex};

const SLOTS:[EquipmentSlot;4]=[EquipmentSlot::Head,EquipmentSlot::Chest,EquipmentSlot::Legs,EquipmentSlot::Feet];
const NAMES:[&str;4]=["helmet","chestplate","leggings","boots"];
pub(crate) const NIGHT_ON:&str="equivalent:night_on";

pub(crate) fn tier(slot:usize,id:&str)->u8 {
    let Some((material,piece))=id.strip_prefix("equivalent:").and_then(|s|s.split_once('_')) else{return 0};
    if NAMES.get(slot).copied()!=Some(piece){return 0}
    match material{"dm"=>1,"rm"=>2,"gem"=>3,_=>0}
}
fn equipped(h:&dyn Host,l:LivingRef,i:usize)->bool {
    l.equipment(h,SLOTS[i]).is_some_and(|s|tier(i,&s.item().id(h))==3)
}

// Java damage source identity (fall/drown) and pre-26.3 bypass/explosion flags.
fn resist(ids:[u8;4],kind:&str,hit:f32)->f32 {
    if !hit.is_finite()||hit<=0.0||matches!(kind,"minecraft:out_of_world"|"minecraft:generic_kill"|"minecraft:outside_border"){return 0.}
    let blast=matches!(kind,"minecraft:explosion"|"minecraft:player_explosion"|"minecraft:bad_respawn_point"|"minecraft:fireworks");
    let bypass=matches!(kind,"minecraft:drown"|"minecraft:fall"|"minecraft:magic"|"minecraft:indirect_magic"|
        "minecraft:dragon_breath"|"minecraft:wither"|"minecraft:starve"|"minecraft:freeze"|"minecraft:in_wall"|
        "minecraft:cramming"|"minecraft:fly_into_wall"|"minecraft:sonic_boom"|"minecraft:on_fire"|
        "minecraft:dry_out"|"minecraft:generic"|"minecraft:ender_pearl");
    ids.into_iter().enumerate().map(|(i,t)|{
        if !(1..=3).contains(&t){return 0.}
        let t=t as usize;
        let weight=if i==0||i==3{0.2}else{0.3};
        let nominal:f32=if t==1{0.8}else{0.9};
        let max:f32=if blast{[0.,350.,500.,750.][t]}
        else if (i==0&&kind=="minecraft:drown")||(i==3&&kind=="minecraft:fall"){[0.,5.,10.,15.][t]/weight}
        else if bypass{0.}else if i==0||i==3{[0.,100.,250.,400.][t]}
        else{[0.,150.,350.,500.][t]};
        nominal.max(max/hit)*weight
    }).sum::<f32>().clamp(0.0,1.0)
}
pub(crate) fn damage(ids:[u8;4],e:&mut LivingIncomingDamageEvent<'_>)->Flow {
    let ty=e.source.damage_type;
    if (ids[1]==3 && matches!(ty,"minecraft:in_fire"|"minecraft:on_fire"|"minecraft:lava"|"minecraft:hot_floor"|
        "minecraft:unattributed_fireball"|"minecraft:fireball"))
        || (ids[3]==3 && ty=="minecraft:fall") {return Flow::Cancel}
    let old=e.container.new_damage();
    let r=resist(ids,ty,old);
    if r>=1.0{return Flow::Cancel}
    if r>0.0{e.container.set_new_damage(old-old*r);}
    Flow::Continue
}

// Forge's per-player 20-tick shared heal/feed timers decrement only when armed and retain
// their remaining count across swaps. Cooldown is zero on the first eligible tick.
#[derive(Default)]
pub(crate) struct State {
    timers: Mutex<BTreeMap<u128,[u8;2]>>,
    server_ticks:Mutex<BTreeMap<u128,i32>>,
    client_ticks:std::sync::atomic::AtomicU32,
    jumps: Mutex<BTreeMap<u32,u32>>,
    fresh_jumps:Mutex<BTreeSet<u32>>,
    ready:Mutex<BTreeSet<u128>>,
}
fn lock<T>(m:&Mutex<T>)->std::sync::MutexGuard<'_,T>{m.lock().unwrap_or_else(|e|e.into_inner())}
fn timer(t:&mut u8,wants:bool)->bool {
    if *t>0{*t-=1;}
    if wants&&*t==0{*t=20;true}else{false}
}
// ABI-1's player entity_tick_count is optional (26.3 only exports it for other entity types).
pub(crate) fn server_now(state:&State,h:&dyn ServerHost,p:PlayerRef)->i32 {
    if let Some(n)=p.entity().tick_count(h){return n;}
    let mut ticks=lock(&state.server_ticks);
    let n=ticks.entry(p.uuid()).or_default();
    *n=n.wrapping_add(1);
    *n
}
pub(crate) fn logout(state:&State,uuid:u128){
    lock(&state.timers).remove(&uuid);
    lock(&state.server_ticks).remove(&uuid);
    lock(&state.ready).remove(&uuid);
    lock(&state.jumps).clear();
    lock(&state.fresh_jumps).clear();
}
pub(crate) fn jump(state:&State,e:&LivingJumpEvent<'_>){
    if e.kind=="minecraft:player"{lock(&state.fresh_jumps).insert(e.entity);}
}

pub(crate) fn tick(state:&State,h:&mut dyn ServerHost,p:PlayerRef,l:LivingRef,eq:&[Option<ItemStack>;4],ids:[u8;4],n:i32){
    let ent=p.entity();
    if ids[0]==3 {
        if eq[0].as_ref().is_some_and(|it|crate::gear::number(it,NIGHT_ON)>0) && n%20==0{
            crate::gear::effect(h,l,"minecraft:night_vision",220);
        }
    }
    if ids[1]==3 && ent.fire_ticks(h).is_some_and(|t|t>0){let _=ent.clear_fire(h);}
    if ids[3]==3{let _=ent.reset_fall_distance(h);}
    if ids[0]==3||ids[1]==3{
        let heal=ids[0]==3&&matches!((l.health(h),l.max_health(h)),(Some(a),Some(b)) if a>0.&&a<b);
        let feed=ids[1]==3&&p.food(h).is_some_and(|f|f.level<20);
        let (heal,feed)={
            let mut ts=lock(&state.timers);
            let t=ts.entry(p.uuid()).or_default();
            (ids[0]==3&&timer(&mut t[0],heal),ids[1]==3&&timer(&mut t[1],feed))
        };
        if heal{let _=l.heal(h,2.);}
        if feed&&p.feed(h,2,10.){let _=ent.game_event(h,"minecraft:eat");}
    }
    if ids[2]==3&&p.is_secondary_use_active(h)==Some(true){
        if let (Some(level),Some(pos))=(p.level(h),ent.position(h)) {
            if let Some(near)=level.entities_in(h,pos.map(|x|x-3.5),pos.map(|x|x+3.5)){
                for target in near.into_iter().take(96){
                    if target==ent{continue}
                    let projectile=h.projectile(target);
                    if let Some(proj)=projectile {
                        if target.on_ground(h)==Some(true)||proj.owner(h)==Some(ent){continue;}
                    }else if h.mob(target).is_none(){continue;}
                    let (Some(at),Some(vel))=(target.position(h),target.velocity(h)) else{continue};
                    let delta:[f64;3]=std::array::from_fn(|i|at[i]-pos[i]);
                    let distance=delta.into_iter().map(|x|x*x).sum::<f64>().sqrt();
                    if distance.is_finite(){
                        let _=target.set_velocity(h,std::array::from_fn(|i|vel[i]+delta[i]*(2./3.)/(distance+0.1)));
                    }
                }
            }
            if let (Some(v),Some([min,max]))=(ent.velocity(h),ent.bounding_box(h)) &&
                v.into_iter().all(f64::is_finite)&&v[1] < -0.08
            {
                let lo=std::array::from_fn(|i| min[i]+v[i]-2.);
                let hi=std::array::from_fn(|i| max[i]+v[i]+2.);
                if let Some(near)=level.entities_in(h,lo,hi){
                    for target in near.into_iter().take(96){
                        if target==ent||!h.living(target).is_some_and(|l|l.alive(h)==Some(true)){continue}
                        if target.kind(h).is_some_and(|k|k.id(h)=="minecraft:player"){
                            let Some(other)=target.uuid(h).and_then(|uuid|h.player(uuid)) else{continue};
                            if p.can_harm(h,other)!=Some(true){continue}
                        }
                        let _=target.hurt(h,"minecraft:player_attack",(-v[1] as f32)*6.,Some(ent),Some(ent));
                    }
                }
            }
        }
    }
}

pub(crate) fn client_tick(state:&State,h:&mut dyn ClientHost) {
    let Some(p)=h.local_player() else{return};
    let ent=p.entity();
    let Some(l)=h.living(ent) else{return};
    let n=state.client_ticks.fetch_add(1,std::sync::atomic::Ordering::Relaxed);
    let airborne=ent.on_ground(h)==Some(false);
    let fresh=lock(&state.fresh_jumps).remove(&ent.id());
    if fresh{lock(&state.jumps).insert(ent.id(),n);}
    let recent=lock(&state.jumps).get(&ent.id()).is_some_and(|j|n.wrapping_sub(*j)<5);
    let Some(mut vel)=ent.velocity(h) else{return};
    let old=vel;
    if airborne && equipped(h,l,2) && p.is_secondary_use_active(h)==Some(true) && vel[1]>-8. && !recent{
        vel[1]-=0.3199999928474426;
    }
    if equipped(h,l,3) {
        let flying=p.abilities(h).is_some_and(|a|a.flying);
        if !flying && l.is_jumping(h)==Some(true){vel[1]+=0.1;}
        if airborne && vel[1]<=0.{vel[1]*=0.9;}
        // 26.3 exports the local view vector, not the vanilla signed forward-input field.
        // Use velocity relative to that view to avoid boosting backwards movement.
        if airborne && !flying && let Some(view)=ent.view_vector(h){
            let forward=vel[0]*view[0]+vel[2]*view[2];
            let speed=vel.into_iter().map(|x|x*x).sum::<f64>().sqrt();
            let scale=if forward < -0.005{0.9}else if forward > 0.005&&speed<3.{1.1}else{1.};
            vel[0]*=scale;vel[2]*=scale;
        }
    }
    if vel!=old&&vel.into_iter().all(f64::is_finite){h.push_player(std::array::from_fn(|i|(vel[i]-old[i]) as f32));}
}

// Saved with the world; never read config from another mod or alter a Minecraft gamerule.
const OFFENSIVE_FILE:&str="gem-offensive.txt";
pub(crate) fn command(state:&State,h:&mut dyn ServerHost,p:PlayerRef,action:&str,choice:Option<&str>)->bool{
    if action=="gem_offense"{
        if p.permission_level(h).unwrap_or(0)<2{return true}
        let Ok(path)=ConfigPath::new(OFFENSIVE_FILE) else{return true};
        let on=match choice{
            Some("on")=>true,Some("off")=>false,
            _=>{
                let on=h.world_data_files().read(&path).is_ok_and(|x|x==b"on\n");
                crate::say(h,p,if on{"宝石护甲攻击已启用（雷击、爆炸可破坏地形）"}else{"宝石护甲攻击默认关闭。管理员可用 /ee gem_offense on 启用雷击与地形破坏。"});return true
            }
        };
        let value: &[u8]=if on{b"on\n"}else{b"off\n"};
        if h.world_data_files().write(&path,value).is_ok(){
            crate::say(h,p,if on{"已启用宝石护甲攻击：雷击和胸甲爆炸可造成地形破坏。"}else{"已关闭宝石护甲雷击和爆炸。"});
        }else{crate::say(h,p,"无法保存当前世界的宝石护甲设置。");}
        return true
    }
    if action=="gem_arm"{
        if crate::gear::held(h,p).is_some_and(|(_,item)|item.count()>0){
            crate::say(h,p,"请空出主手再启动护甲技能");return true
        }
        if !h.living(p.entity()).is_some_and(|l|(0..4).any(|i|equipped(h,l,i))){
            crate::say(h,p,"请先穿上一件宝石护甲");return true
        }
        let ready= {
            let mut flags=lock(&state.ready);
            if flags.remove(&p.uuid()){false}else{flags.insert(p.uuid());true}
        };
        crate::say(h,p,if ready{"宝石护甲主动技能已就绪"}else{"已收起宝石护甲主动技能"});
        return true
    }
    let slot=match action{"zap"=>0,"nova"=>1,_=>return false};
    if !crate::table_allowed(h,p){return true}
    let enabled=ConfigPath::new(OFFENSIVE_FILE).ok().is_some_and(|path|h.world_data_files().read(&path).is_ok_and(|x|x==b"on\n"));
    if !enabled{crate::say(h,p,"本世界的宝石护甲攻击未启用。");return true}
    if crate::gear::held(h,p).is_some_and(|(_,item)|item.count()>0){crate::say(h,p,"请空出主手再使用护甲技能。");return true}
    if !lock(&state.ready).contains(&p.uuid()){crate::say(h,p,"请先用 /ee gem_arm 启动护甲主动技能。");return true}
    if !h.living(p.entity()).is_some_and(|l|equipped(h,l,slot)){
        crate::say(h,p,if slot==0{"请先戴上宝石头盔"}else{"请先穿上宝石胸甲"});return true
    }
    let Some(level)=p.level(h)else{return true};
    let player=p.entity();
    if slot==0{
        let (Some(from),Some(dir))=(player.eye_position(h),player.view_vector(h))else{return true};
        let end=std::array::from_fn(|i|from[i]+120.*dir[i]);
        let Some(spot)=level.clip(h,from,end,ClipBlock::Outline,ClipFluid::None).filter(|hit|!hit.miss&&!hit.world_border)else{
            crate::say(h,p,"准星没有指到已加载的方块");return true
        };
        let hit=[f64::from(spot.block[0])+0.5,f64::from(spot.block[1]),f64::from(spot.block[2])+0.5];
        let _=level.strike_lightning(h,hit,false);
    }else if let Some(pos)=player.position(h){
        let _=level.explode(h,Some(player),pos,9.,true,ExplosionInteraction::Tnt,ExplosionSettings::default());
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]fn armor_slot_matches(){assert_eq!(tier(0,"equivalent:dm_sword"),0);assert_eq!(tier(3,"equivalent:gem_boots"),3);assert_eq!(tier(0,"equivalent:gem_boots"),0);}
    #[test]fn mixed_set_and_bypass_damage(){
        assert_eq!(resist([1,0,0,0],"minecraft:drown",4.),1.);
        assert_eq!(resist([0,3,0,0],"minecraft:lava",100.),1.);
        assert!((resist([1,2,3,0],"minecraft:magic",10.)-0.7).abs()<0.001);
        assert_eq!(resist([3;4],"minecraft:out_of_world",4.),0.);
        assert_eq!(resist([3;4],"minecraft:bad_respawn_point",750.),1.);
    }
    #[test]fn armor_timer_starts_immediately_then_20_ticks(){
        let mut t=0;
        assert!(timer(&mut t,true));
        for _ in 0..19 {assert!(!timer(&mut t,true))}
        assert!(timer(&mut t,true));
    }
}
