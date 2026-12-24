use huan_core::scyrox::{apply_v6s_button_action, read_v6s_overview, V6sButtonAction, V6S_WIRED_PID};
fn main() {
    if !std::env::args().any(|a| a == "--allow-write") { std::process::exit(2); }
    let before = read_v6s_overview(Some(V6S_WIRED_PID)).ok().flatten().expect("wired V6S");
    let clean = |label:&str, target_key:u8, target:V6sButtonAction| -> bool {
        let changed = apply_v6s_button_action(V6S_WIRED_PID,target_key,target.clone());
        let ok = changed.as_ref().is_ok_and(|o| o.success && o.changed && o.target_verified);
        let original = match before.snapshot.button_mappings.iter().find(|m| m.key==target_key).map(|m| m.action.clone()) { Some(a)=>a,None=>return false };
        let restored = apply_v6s_button_action(V6S_WIRED_PID,target_key,original);
        let restored_ok = restored.as_ref().is_ok_and(|o| o.success && o.changed && o.target_verified);
        let after=read_v6s_overview(Some(V6S_WIRED_PID)).ok().flatten();
        let equal=after.is_some_and(|a|{let mut x=a.snapshot.clone();let mut y=before.snapshot.clone();x.report_types.clear();y.report_types.clear();x==y});
        println!("{label}: changed={ok} restored={restored_ok} equalBaseline={equal}");
        if let Ok(o)=changed {println!("  write: {}",o.message)}; if let Ok(o)=restored {println!("  restore: {}",o.message)}
        ok&&restored_ok&&equal
    };
    let k=clean("keyboard Ctrl+C on key1",1,V6sButtonAction::Keyboard{modifiers:1,hid_key:6});
    let m=clean("consumer Volume+ on key4",4,V6sButtonAction::Consumer{usage:233});
    println!("keyboard={k} consumer={m}");
    if !(k&&m){std::process::exit(1)}
}
