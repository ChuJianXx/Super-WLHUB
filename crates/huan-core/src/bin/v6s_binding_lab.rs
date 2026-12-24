use huan_core::scyrox::{create_v6s_macro, delete_v6s_macro, replace_v6s_macro, read_v6s_overview, V6sButtonAction, V6sLink, V6sMacroEvent, V6S_WIRED_PID};
fn main(){
    if !std::env::args().any(|a|a=="--allow-write"){std::process::exit(2)}
    if std::env::args().any(|a|a=="--cleanup"){
        match delete_v6s_macro(V6S_WIRED_PID,2){Ok(o)=>println!("cleanup success={} msg={}",o.success,o.message),Err(e)=>println!("cleanup err={e}")}
        return;
    }
    if std::env::args().any(|a|a=="--raw-delete"){ let l=V6sLink::open(Some(V6S_WIRED_PID)).expect("open"); let _=l.delete_macro_definition(2); std::thread::sleep(std::time::Duration::from_millis(350)); let o=read_v6s_overview(Some(V6S_WIRED_PID)).ok().flatten().expect("read"); println!("raw mapping={:?} macro={:?}",o.snapshot.button_mappings,o.snapshot.macros[2]); return; }
    let baseline=read_v6s_overview(Some(V6S_WIRED_PID)).ok().flatten().expect("wired");
    if baseline.snapshot.active_profile_index!=1 || !baseline.snapshot.macros[2].events.is_empty(){eprintln!("guard state");std::process::exit(2)}
    let created=create_v6s_macro(V6S_WIRED_PID,2,"绑定测试",&[V6sMacroEvent{code:30,state:1,delay:30},V6sMacroEvent{code:30,state:0,delay:0}]);
    if !created.as_ref().is_ok_and(|o|o.success){eprintln!("create failed");std::process::exit(1)}
    let link=V6sLink::open(Some(V6S_WIRED_PID)).expect("open");
    let binding=link.write_button_action(4,&V6sButtonAction::Macro{mode:1,count:1,slot:2});
    std::thread::sleep(std::time::Duration::from_millis(250));
    let bound=read_v6s_overview(Some(V6S_WIRED_PID)).ok().flatten();
    let bound_ok=binding.is_ok() && bound.as_ref().is_some_and(|o|o.snapshot.button_mappings.iter().any(|m|m.key==4 && m.action==V6sButtonAction::Macro{mode:1,count:1,slot:2}));
    println!("bound={bound_ok}");
    let replaced=replace_v6s_macro(V6S_WIRED_PID,2,"覆盖测试",&[V6sMacroEvent{code:31,state:1,delay:42},V6sMacroEvent{code:31,state:0,delay:0}]);
    let replace_ok=replaced.as_ref().is_ok_and(|o|o.success&&o.changed&&o.target_verified&&o.overview.as_ref().is_some_and(|v|v.snapshot.macros[2].name=="覆盖测试"&&v.snapshot.macros[2].events.len()==2&&v.snapshot.button_mappings.iter().any(|m|m.key==4&&m.action==V6sButtonAction::Macro{mode:1,count:1,slot:2})));
    match &replaced{Ok(o)=>println!("replace success={} msg={}",o.success,o.message),Err(e)=>println!("replace err={e}")}
    let deleted=delete_v6s_macro(V6S_WIRED_PID,2);
    let deleted_ok=deleted.as_ref().is_ok_and(|o|o.success && o.changed && o.target_verified && o.overview.as_ref().is_some_and(|v|v.snapshot.macros[2].events.is_empty() && !v.snapshot.button_mappings.iter().any(|m|m.key==4 && matches!(m.action,V6sButtonAction::Macro{..}))));
    match &deleted {Ok(o)=>println!("delete success={} msg={}",o.success,o.message),Err(e)=>println!("delete err={e}")}
    let restore=link.write_button_action(4,&V6sButtonAction::Mouse{action:4});
    std::thread::sleep(std::time::Duration::from_millis(300));
    let after=read_v6s_overview(Some(V6S_WIRED_PID)).ok().flatten();
    let equal=after.is_some_and(|a|{let mut x=a.snapshot.clone();let mut y=baseline.snapshot.clone();x.report_types.clear();y.report_types.clear();x==y});
    println!("deleted={deleted_ok} restore_binding={} equalBaseline={equal}",restore.is_ok());
    if !(bound_ok&&replace_ok&&deleted_ok&&equal){std::process::exit(1)}
}
