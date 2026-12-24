use huan_core::scyrox::{create_v6s_macro, delete_v6s_macro, read_v6s_overview, V6sLink, V6sMacroEvent, V6S_WIRED_PID};
use std::time::Duration;
fn main() {
    if !std::env::args().any(|a| a == "--allow-write") { std::process::exit(2); }
    if std::env::args().any(|a| a == "--delete-ui-test") {
        let link = V6sLink::open(Some(V6S_WIRED_PID)).expect("wired V6S");
        let _ = link.delete_macro_definition(0);
        std::thread::sleep(Duration::from_millis(300));
        let after = read_v6s_overview(Some(V6S_WIRED_PID)).ok().flatten().expect("after cleanup");
        println!("macro0_name={} macro0_events={} active={}", after.snapshot.macros[0].name, after.snapshot.macros[0].events.len(), after.snapshot.active_profile_index);
        return;
    }
    let baseline = read_v6s_overview(Some(V6S_WIRED_PID)).ok().flatten().expect("wired V6S");
    let original = baseline.snapshot.active_profile_index;
    if original != 1 || !baseline.snapshot.macros[2].events.is_empty() { eprintln!("guard refused non-baseline state"); std::process::exit(2); }
    let name = "事务测试";
    let events = vec![V6sMacroEvent { code: 30, state: 1, delay: 96 }, V6sMacroEvent { code: 30, state: 0, delay: 0 }];
    let result = create_v6s_macro(V6S_WIRED_PID, 2, name, &events);
    let target_ok = result.as_ref().is_ok_and(|o| o.success && o.changed && o.target_verified && o.overview.as_ref().is_some_and(|v| {
        v.snapshot.macros[2].name == name && v.snapshot.macros[2].events == events
    }));
    let mut restored = false;
    if target_ok {
        let cleanup = delete_v6s_macro(V6S_WIRED_PID, 2);
        std::thread::sleep(Duration::from_millis(300));
        restored = cleanup.as_ref().is_ok_and(|o| o.success && o.changed && o.target_verified && o.overview.as_ref().is_some_and(|v| v.snapshot.macros[2].events.is_empty())) && read_v6s_overview(Some(V6S_WIRED_PID)).ok().flatten().is_some_and(|after| {
            let mut a = after.snapshot.clone(); let mut b = baseline.snapshot.clone(); a.report_types.clear(); b.report_types.clear(); a == b
        });
        match &cleanup { Ok(o)=>println!("delete: success={} changed={} verified={} msg={}",o.success,o.changed,o.target_verified,o.message), Err(e)=>println!("delete error={e}") }
    }
    match &result { Ok(o) => println!("target={target_ok} changed={} verified={} message={}",o.changed,o.target_verified,o.message), Err(e) => println!("error={e}") }
    println!("restored={restored}"); if !(target_ok && restored) { std::process::exit(1); }
}
