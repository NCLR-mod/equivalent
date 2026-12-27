use mod_api::*;
use mod_api::text::TextContent;
use std::sync::Mutex;
use crate::{UI_MARK,PICKED,FOCUS,RING,UI_HEADER,emc,SIZE,PREVIOUS,NEXT_PAGE};

const RIGHT: [(f32,f32);16]=[(158.,9.),(176.,13.),(193.,30.),(199.,50.),(193.,70.),(176.,87.),(158.,91.),(140.,87.),(123.,70.),(116.,50.),(123.,30.),(140.,13.),(158.,31.),(177.,50.),(158.,69.),(139.,50.)];
const LEFT: [(f32,f32);8]=[(43.,23.),(34.,41.),(52.,41.),(16.,50.),(70.,50.),(34.,59.),(52.,59.),(43.,77.)];
const SEARCH: [f32;4]=[88.,8.,45.,10.];
const PREV:[f32;4]=[125.,100.,14.,14.];
const NEXT:[f32;4]=[193.,100.,14.,14.];
const END:usize=SIZE+36;
const MOD_SCREEN:&str="equivalent";

#[derive(Clone, Copy)]
struct Layout { x:f32,y:f32,k:f32 }
impl Layout {
    fn new(rect:[f32;4])->Self{
        // Native 5-row screen: first player item is (8,121), hotbar (8,179).
        // Pixel-touch can bypass mouse callbacks for stacks; make those physical
        // cells equal to the ProjectE's drawn positions (35,117) and (35,175).
        Self{x:rect[0]+8.-35.,y:rect[1]+121.-117.,k:1.}
    }
    fn rect(self,[x,y,w,h]:[f32;4])->[f32;4]{[self.x+x*self.k,self.y+y*self.k,w*self.k,h*self.k]}
    fn xy(self,x:f32,y:f32)->[f32;2]{[self.x+x*self.k,self.y+y*self.k]}
    fn mouse(self,p:[f32;2])->[f32;2]{[(p[0]-self.x)/self.k,(p[1]-self.y)/self.k]}
}
#[derive(Clone,Copy,Eq,PartialEq)]
enum Hit {Slot(usize),Search}
fn hit_rect([x,y]:[f32;2],[l,t,w,h]:[f32;4])->bool{
    x>=l&&x<l+w&&y>=t&&y<t+h
}
fn slot_rect(slot:usize)->Option<[f32;4]>{
    let (x,y)=match slot {
        0..=15=> RIGHT[slot],
        RING..=27=>LEFT[slot-RING],
        FOCUS=>(158.,50.),
        43=>(89.,97.),
        44=>(107.,97.),
        SIZE..END=>{
            let p=slot-SIZE;
            let row=p/9;
            (35.+(p%9) as f32*18.,if row==3 {175.}else{117.+row as f32*18.})
        }
        _=>return None,
    };
    Some([x,y,16.,16.])
}
fn hit(p:[f32;2])->Option<Hit> {
    if hit_rect(p,SEARCH) {return Some(Hit::Search);}
    for (r,i) in [(PREV,PREVIOUS as usize),(NEXT,NEXT_PAGE as usize)] {if hit_rect(p,r){return Some(Hit::Slot(i));}}
    (0..END).filter_map(|i|slot_rect(i).map(|r|(i,r))).find(|(_,r)|hit_rect(p,*r)).map(|(i,_)|Hit::Slot(i))
}
#[derive(Default)]
pub struct Ui {
    focus:bool,
    query:String,
    observed:String,
    delay:Option<u8>,
    submitted:Option<String>,
    press:Option<(Hit,i32,Option<MenuRef>)>,
    clicks:Vec<(MenuRef,MenuClick)>,
    samples:Vec<(usize,ItemStack)>,
    sampled:Option<MenuRef>,
    hidden:Vec<usize>,
    age:u8,
    head:Option<Head>,
    rev:u32,
    pending:Option<(u32,u8)>,
    drag:Option<ItemStack>,
    drag_slot:Option<usize>,
    close:bool,
    // 正在由 tick 调引擎 close_screen 关屏；这期间引擎内部会重发一次 Escape 按键钩子，
    // 必须放行（否则本模组的 key() 又取消掉引擎的关闭，导致转换桌关不掉）。
    closing:bool,
    // 转换桌模组屏幕当前是否已经盖上去过；用来识别引擎（屏幕 ESC 按钮/直接 Escape）
    // 把模组屏退回容器屏的动作，此时应当关闭整个转换桌而不是重新盖回模组屏。
    was_mod:bool,
}
#[derive(Clone,Default)]
struct Head {balance:String,page:String,pages:String,hidden:String,filter:String,notice:String,rev:u32}
fn header(s:&str)->Option<Head> {
    let mut l=s.strip_prefix(UI_MARK)?.splitn(6,'|');
    Some(Head{balance:l.next()?.into(),page:l.next()?.into(),pages:l.next()?.into(),hidden:l.next()?.into(),filter:l.next()?.into(),notice:l.next().unwrap_or("").into(),rev:0})
}
/// 服务端原地刷新时标题不变，动态数据从隐藏槽 39 的石头读取。
fn decode_header(s:&ItemStack)->Option<Head>{
    let d=crate::gear::data(s);
    let num=|k:&str| match d.get(&k.into()) {
        Some(Tag::Long(n))=>Some(*n),
        Some(Tag::Int(n))=>Some(i64::from(*n)),
        _=>None,
    };
    let text=|k:&str| match d.get(&k.into()) {
        Some(Tag::String(t))=>Some(t.to_string_lossy()),
        _=>None,
    };
    Some(Head{
        balance:num("equivalent:balance")?.to_string(),
        page:num("equivalent:page")?.to_string(),
        pages:num("equivalent:pages")?.to_string(),
        hidden:text("equivalent:hidden")?,
        filter:text("equivalent:filter")?,
        notice:text("equivalent:notice")?,
        rev:num("equivalent:rev").unwrap_or(0) as u32,
    })
}
fn title_head(screen:&ScreenView<'_>)->Option<Head>{
    match &screen.title?.content { TextContent::Literal(s)=>header(s), _=>None }
}
fn hidden_menu_slots(s:&str)->Vec<usize> {
    s.split(',').filter_map(|v|v.parse::<u32>().ok()).filter_map(|inv|match inv {
        0..=8=>Some(SIZE+27+inv as usize),
        9..=35=>Some(SIZE+(inv-9) as usize),
        _=>None,
    }).collect()
}
pub fn is_table(screen:&ScreenView<'_>)->bool {
    (screen.id=="inventory"||screen.id=="mod") && matches!(&screen.title.as_ref().map(|t|&t.content),Some(TextContent::Literal(s)) if s.starts_with(UI_MARK))
}
/// 转换桌自绘屏幕盖在 5 行容器菜单上时，ScreenView.rect 是整窗；按原版容器屏
/// 的居中规则恢复 176×204 面板矩形，坐标与 0.6.11 的点击/绘制完全一致。
fn panel(screen:&ScreenView<'_>)->[f32;4]{
    if screen.id=="mod" {
        let [w,h]=[screen.rect[2],screen.rect[3]];
        [((w-176.)/2.).trunc(),((h-204.)/2.).trunc(),176.,204.]
    } else { screen.rect }
}
fn menu(host:&dyn ClientHost)->Option<MenuRef>{
    host.local_player()?.container_menu(host)
}
pub fn tick(m:&Mutex<Ui>,h:&mut dyn ClientHost){
    let title=h.screen_title();
    let closing={let Ok(mut a)=m.lock() else{return}; if a.close && !a.closing {a.close=false;a.closing=true;true}else{false}};
    if closing {
        if h.mod_screen()==Some(MOD_SCREEN){h.mod_screen_close(MOD_SCREEN);}
        let _=h.close_screen();
        if let Ok(mut ui)=m.lock(){*ui=Ui::default();}
        return;
    }
    if !title.as_deref().is_some_and(|t|t.starts_with(UI_MARK)) {
        if let Ok(mut ui)=m.lock(){if ui.sampled.is_some()||ui.head.is_some(){*ui=Ui::default();}}
        return;
    }
    let Some(active)=menu(h) else{return};
    let head=active.slot(h,UI_HEADER).flatten().and_then(|s|decode_header(&s))
        .or_else(|| title.as_deref().and_then(header));
    let Some(head)=head else{return};
    // 用本模组自己的屏幕盖住容器屏：iPad 的像素触控直点路径只接管 Inventory/Creative，
    // 不会再绕过鼠标钩子直接把触摸当原版槽位点击（拖到火焰、长按/拖拽都走本界面逻辑）。
    if h.mod_screen()!=Some(MOD_SCREEN){
        let was={let Ok(a)=m.lock() else{return}; a.was_mod};
        if was {
            // 屏幕左上角 ESC 按钮直接调引擎 key_pressed(Escape)，不走 mod 的按键钩子：
            // 引擎已把模组屏退回底层容器屏。这里把容器菜单也关掉，不能再次盖回模组屏。
            let _=h.close_screen();
            if let Ok(mut ui)=m.lock(){*ui=Ui::default();}
            return;
        }
        let _=h.mod_screen_open_over_menu(MOD_SCREEN);
    }
    if h.mod_screen()==Some(MOD_SCREEN){if let Ok(mut a)=m.lock(){a.was_mod=true;}}
    let hidden=hidden_menu_slots(&head.hidden);
    let (clicks,search,refresh)={
        let Ok(mut a)=m.lock() else{return};
        a.rev=head.rev;
        a.head=Some(head.clone());
        if let Some((rev,ticks))=a.pending {
            if head.rev!=rev || ticks==0 {a.pending=None;} else {a.pending=Some((rev,ticks-1));}
        }
        let hidden_changed=a.hidden!=hidden;
        a.hidden=hidden.clone();
        if a.sampled.is_none() || head.filter!=a.observed {
            a.observed=head.filter.clone();
            if a.submitted.as_deref()==Some(head.filter.as_str()) {a.submitted=None;}
            if !a.focus && a.delay.is_none() && a.submitted.is_none() {a.query=head.filter.clone();}
        }
        let clicks=std::mem::take(&mut a.clicks).into_iter().filter(|(menu,_)|*menu==active).map(|(_,click)|click).collect::<Vec<_>>();
        let search=match a.delay {
            Some(0|1)=>{
                a.delay=None;
                let q=a.query.trim().to_ascii_lowercase();
                if q==head.filter {None}
                else {
                    a.submitted=Some(q.clone());
                    Some(if q.is_empty(){"/emc clear".to_owned()}else{format!("/emc search {}",q)})
                }
            },
            Some(n)=>{a.delay=Some(n-1);None},
            _=>None,
        };
        a.age=a.age.wrapping_add(1);
        // 点击后等服务器新的 header rev 回来再采样，避免把客户端预测出来的空槽画到界面上。
        let refresh=a.pending.is_none() && (a.sampled!=Some(active)||hidden_changed||a.age%2==0);
        (clicks,search,refresh)
    };
    if !clicks.is_empty() { let _=active.click(h,&clicks); }
    if let Some(s)=search { let _=h.send_chat(&s); }
    if refresh {
        let wanted=(0..16).chain(RING..RING+8).chain([PICKED,FOCUS]).chain(SIZE..END)
            .filter(|i|!hidden.contains(i));
        let samples=wanted.filter_map(|i|active.slot(h,i).flatten().map(|s|(i,s))).collect();
        if let Ok(mut a)=m.lock(){a.samples=samples;a.sampled=Some(active);}
    }
}
pub fn mouse(m:&Mutex<Ui>,h:&dyn ClientHost,s:&ScreenView<'_>,button:i32,_modifiers:u32,release:bool)->Flow{
    if !is_table(s) {return Flow::Continue;}
    if !matches!(button,0|1){return Flow::Cancel;}
    let active=menu(h);
    let Ok(mut a)=m.lock() else{return Flow::Cancel};
    let head=a.head.clone().or_else(|| title_head(s));
    let action=hit(Layout::new(panel(s)).mouse(s.mouse))
        .filter(|v|!matches!(v,Hit::Slot(i) if a.hidden.contains(i)));
    let pickup=|slot|MenuClick::Pickup{slot:Some(slot),button:if button==0 {MouseButton::Left}else{MouseButton::Right}};
    if !release {
        a.drag=None;
        a.drag_slot=None;
        // 按下时只记录本地拖拽样本，不提前发送 Pickup：否则客户端预测把物品提到
        // 光标、服务器回包又清掉 carried，物品会立刻弹回原格。松手时再一次性提交。
        if button==0
            && let Some(Hit::Slot(i))=action && i>=SIZE
            && let Some((_,item))=a.samples.iter().find(|(j,_)|*j==i) {
            a.drag=Some(item.clone());
            a.drag_slot=Some(i);
        }
        a.press=action.map(|v|(v,button,active));
        return Flow::Cancel;
    }
    a.drag=None;
    a.drag_slot=None;
    if let Some((what,before,then))=a.press.take()
        && before==button && then==active {
        match (what,action) {
            (Hit::Search,Some(Hit::Search))=>{
                a.focus=true;
                if button==1{a.query.clear();a.delay=Some(1);}
                let _=h.play_local_sound(&SoundPlay::ui("minecraft:ui.button.click"),0);
            }
            (Hit::Slot(i),Some(Hit::Slot(44))) if i>=SIZE && i!=44=>{
                a.focus=false;
                if let Some(active)=active && a.clicks.len()<=14 {
                    // 松手在火焰上：先选中按下的背包物品，再点火焰烧掉，同批到达服务端。
                    a.clicks.push((active,pickup(i)));
                    a.clicks.push((active,pickup(44)));
                    a.pending=Some((a.rev,20));
                }
            }
            (Hit::Slot(i),Some(Hit::Slot(j))) if i==j=>{
                a.focus=false;
                if let Some(h)=head {
                    if (j==PREVIOUS as usize && h.page=="1") || (j==NEXT_PAGE as usize && h.page==h.pages) {return Flow::Cancel}
                }
                if let Some(active)=active && a.clicks.len()<16 {
                    // 始终发送普通 Pickup，不发送 QuickMove；避免触屏 Shift 粘住或长按被当成整组购买/出售。
                    a.clicks.push((active,pickup(i)));
                    a.pending=Some((a.rev,20));
                    if j<SIZE {let _=h.play_local_sound(&SoundPlay::ui("minecraft:ui.button.click"),0);}
                }
            }
            _=>{a.focus=false;}
        }
    }
    Flow::Cancel
}
pub fn character(m:&Mutex<Ui>,s:&ScreenView<'_>,c:char)->Flow{
    if !is_table(s) {return Flow::Continue;}
    let Ok(mut a)=m.lock() else{return Flow::Continue};
    if !a.focus {return Flow::Continue;}
    if !c.is_control() && c!='§' && c!='|' && a.query.chars().count()<48 {
        a.query.push(c);a.delay=Some(6);
    }
    Flow::Cancel
}
pub fn key(m:&Mutex<Ui>,s:&ScreenView<'_>,k:&str)->Flow{
    if !is_table(s) {return Flow::Continue;}
    let Ok(mut a)=m.lock() else{return Flow::Continue};
    if a.closing {return Flow::Continue;}
    if k=="key.keyboard.escape" {
        a.focus=false;
        a.close=true;
        return Flow::Cancel;
    }
    if !a.focus {return Flow::Continue;}
    match k {
        "key.keyboard.backspace"=>{a.query.pop();a.delay=Some(6);}
        "key.keyboard.delete"=>{a.query.clear();a.delay=Some(6);}
        "key.keyboard.enter"|"key.keyboard.keypad.enter"=>{a.focus=false;a.delay=Some(1);}
        _=>{}
    }
    Flow::Cancel
}
fn arrow(d:&mut dyn DrawContext,l:Layout,[x,y,w,h]:[f32;4],label:&str,enabled:bool,hover:bool){
    let face=if !enabled {0xff828282}else if hover{0xffbdbdbd}else{0xff9a9a9a};
    d.fill(l.rect([x,y,w,h]),0xff202020);
    d.fill(l.rect([x+1.,y+1.,w-2.,h-2.]),face);
    d.fill(l.rect([x+1.,y+1.,w-2.,1.]),0xffdedede);
    d.fill(l.rect([x+1.,y+h-2.,w-2.,1.]),0xff555555);
    d.text(label,l.xy(x+((w-d.text_width(label))*0.5).floor(),y+3.),if enabled{0xffffffff}else{0xffc0c0c0},enabled);
}
fn tooltip(d:&mut dyn DrawContext,lines:&[String],[mx,my]:[f32;2]){
    if lines.is_empty(){return}
    let [w,h]=d.size();
    let tw=lines.iter().map(|line|d.text_width(line)).fold(0f32,f32::max)+10.;
    let th=lines.len() as f32*10.+6.;
    let x=(mx+9.).min(w-tw-2.).max(2.);
    let y=(my-10.).min(h-th-2.).max(2.);
    d.fill([x,y,tw,th],0xf2202020);
    d.fill([x+1.,y+1.,tw-2.,1.],0xff646464);
    for (i,line) in lines.iter().enumerate(){d.text(line,[x+5.,y+3.+i as f32*10.],0xffeeeeee,true);}
}
fn icon(d:&mut dyn DrawContext,l:Layout,x:f32,y:f32,s:&ItemStack,quantity:bool){
    let p=l.xy(x,y);
    let _=d.item_stack(s,p,16.*l.k);
    if quantity&&s.count()>1 {
        let a=s.count().to_string();
        d.text(&a,[p[0]+16.*l.k-d.text_width(&a),p[1]+8.*l.k],0xffffffff,true);
    }
}
pub fn render(m:&Mutex<Ui>,h:&dyn ClientHost,e:&mut ScreenRenderPostEvent<'_>){
    if !is_table(e.screen) {return;}
    let Ok(a)=m.lock() else{return};
    let Some(head)=a.head.clone().or_else(|| title_head(e.screen)) else{return};
    let l=Layout::new(panel(e.screen));
    let mouse=l.mouse(e.screen.mouse);
    let hit_hover=hit(mouse).filter(|v|!matches!(v,Hit::Slot(i) if a.hidden.contains(i)));
    let d=&mut *e.draw;
    let [ww,hh]=d.size();
    d.fill([0.,0.,ww,hh],0x55000000);
    if !d.sprite("equivalent:gui/transmutation",[0.,0.,228.,196.],l.rect([0.,0.,228.,196.]),None) {
        d.fill(l.rect([0.,0.,228.,196.]),0xffc6c6c6);
        for i in 0..END {
            if let Some(r)=slot_rect(i){d.fill(l.rect(r),0xff8b8b8b);}
        }
    }
    d.text("转换桌",l.xy(6.,8.),0xff404040,false);
    d.text("EMC",l.xy(6.,92.),0xff404040,false);
    d.text(&head.balance,l.xy(6.,102.),0xff404040,false);
    let raw=if a.focus||a.delay.is_some()||a.submitted.is_some(){&a.query}else{&head.filter};
    let mut query=raw.to_owned();
    if a.focus{query.push('|');}
    while d.text_width(&query)>43.*l.k && !query.is_empty(){
        let Some((idx,_))=query.char_indices().nth(1) else{query.clear();break};
        query.drain(..idx);
    }
    let [sx,sy,sw,sh]=SEARCH;
    d.fill(l.rect([sx-1.,sy-1.,sw+2.,sh+2.]),if a.focus{0xffeeeeee}else{0xff777777});
    d.fill(l.rect(SEARCH),0xff000000);
    d.text(if query.is_empty(){"搜索"}else{&query},l.xy(sx+1.,sy+1.),if query.is_empty(){0xffa0a0a0}else{0xffeeeeee},false);
    arrow(d,l,PREV,"<",head.page!="1",hit_rect(mouse,PREV));
    arrow(d,l,NEXT,">",head.page!=head.pages,hit_rect(mouse,NEXT));
    if !head.notice.is_empty() {
        let line=&head.notice;
        let w=(d.text_width(line)+12.).min(ww-8.);
        let x=(ww-w)*0.5;
        let y=(l.y+198.).min(hh-14.).max(0.);
        d.fill([x,y,w,13.],0xd9212121);
        d.text(line,[x+6.,y+2.],0xfff2f2f2,false);
    }
    if let Some(Hit::Slot(i))=hit_hover
        && let Some(r)=slot_rect(i) {d.fill(l.rect(r),0x55ffffff);}
    let active=menu(h);
    if active==a.sampled && head.filter.is_empty() && head.notice.is_empty() &&
        !a.samples.iter().any(|(i,_)|*i<16) {
        d.text("卖出物品可学习",l.xy(93.,70.),0xff404040,false);
    }
    if active==a.sampled {
        for (i,item) in &a.samples {
            // 拖拽中的物品只画在光标下，原格暂时留空，避免看起来变成两份。
            if a.drag.is_some() && a.drag_slot==Some(*i) {continue;}
            if let Some([x,y,_,_])=slot_rect(*i) {
                icon(d,l,x,y,item,*i>=SIZE);
            }
        }
        if let Some((_,item))=a.samples.iter().find(|(i,_)|*i==PICKED) {
            // Touch has no hover cursor; the picked preview is anchored in the middle.
            icon(d,l,96.,75.,item,true);
        }
        if let Some(item)=&a.drag {
            // While dragging a stack to the fire, draw it under the cursor.
            icon(d,l,mouse[0]-8.,mouse[1]-8.,item,true);
        }
        let tips:Vec<String>=match hit_hover {
            Some(Hit::Search) if !a.focus=>vec!["搜索物品（右键清空）".into()],
            Some(Hit::Slot(43))=>vec!["取消选中".into()],
            Some(Hit::Slot(44))=>{
                if let Some(label)=a.samples.iter().find(|(i,_)|*i==PICKED).and_then(|(_,s)|crate::gear::star_label(h,s)){
                    vec!["克莱因之星：左键存，右键取".into(),"Shift 点击火焰出售空星".into(),label]
                }else{vec!["点背包物品再点火焰，或拖到火焰上出售".into()]}
            },
            Some(Hit::Slot(42))=>vec!["锁定价值上限；空手点击清除".into()],
            Some(Hit::Slot(i)) if (RING..RING+8).contains(&i)=>{
                let mut text=vec!["克莱因之星储能格".into()];
                if let Some(label)=a.samples.iter().find(|(j,_)|*j==i).and_then(|(_,s)|crate::gear::star_label(h,s)){text.push(label);}
                text
            },
            Some(Hit::Slot(i))=>a.samples.iter().find(|(j,_)|*j==i).and_then(|(_,s)|emc(&s.item().id(h)))
                .map(|(_,name,c)|{
                    let mut lines=vec![name.into(),format!("{c} EMC")];
                    if i<16 && head.balance.parse::<i64>().is_ok_and(|n|n<c) {lines.push("EMC 不足".into());}
                    lines
                }).or_else(||a.samples.iter().find(|(j,_)|*j==i).and_then(|(_,s)|crate::gear::star_label(h,s)).map(|v|vec![v])).unwrap_or_default(),
            _=>Vec::new()
        };
        tooltip(d,&tips,e.screen.mouse);
    }
}