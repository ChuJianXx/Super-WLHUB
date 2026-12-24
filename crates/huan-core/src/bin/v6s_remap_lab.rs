use huan_core::scyrox::{apply_v6s_mouse_mapping, read_v6s_overview, V6sButtonAction, V6S_WIRED_PID};
fn main() {
    if !std::env::args().any(|a| a == "--allow-write") { eprintln!("requires --allow-write"); std::process::exit(2); }
    let before = read_v6s_overview(Some(V6S_WIRED_PID)).ok().flatten().expect("wired V6S");
    let original = before.snapshot.button_mappings.iter().find(|m| m.key == 1).and_then(|m| if let V6sButtonAction::Mouse { action } = &m.action { Some(*action) } else { None }).expect("mouse binding");
    let target = if original == 2 { 1 } else { 2 };
    let changed = apply_v6s_mouse_mapping(V6S_WIRED_PID, 1, target);
    let changed_ok = changed.as_ref().is_ok_and(|o| o.success && o.changed && o.target_verified);
    let restored = apply_v6s_mouse_mapping(V6S_WIRED_PID, 1, original);
    let restored_ok = restored.as_ref().is_ok_and(|o| o.success && o.changed && o.target_verified);
    let after = read_v6s_overview(Some(V6S_WIRED_PID)).ok().flatten();
    let equal = after.as_ref().is_some_and(|a| { let mut x=a.snapshot.clone(); let mut y=before.snapshot.clone(); x.report_types.clear(); y.report_types.clear(); x==y });
    println!("original={original} target={target} changed={changed_ok} restored={restored_ok} equalBaseline={equal}");
    for (label, o) in [("change", changed), ("restore", restored)] { match o { Ok(v)=>println!("{label}: success={} changed={} restored_on_failure={:?} msg={}",v.success,v.changed,v.restored_on_failure,v.message), Err(e)=>println!("{label}: error={e}") } }
    if !(changed_ok && restored_ok && equal) { std::process::exit(1); }
}
