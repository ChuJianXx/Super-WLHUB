use huan_core::scyrox::{apply_v6s_dpi_stage,select_v6s_dpi_stage,set_v6s_dpi_stage_count,read_v6s_overview,V6sLink,V6S_WIRED_PID};
fn main(){
    if !std::env::args().any(|a|a=="--allow-write"){std::process::exit(2)}
    let before=read_v6s_overview(Some(V6S_WIRED_PID)).ok().flatten().expect("wired");
    if before.snapshot.active_profile_index!=1||before.snapshot.dpi_stage_count<2{eprintln!("unexpected guard state");std::process::exit(2)}
    let original=before.snapshot.dpi[1]; let target=if original==1200{1300}else{1200};
    let changed=apply_v6s_dpi_stage(V6S_WIRED_PID,1,target); let changed_ok=changed.as_ref().is_ok_and(|o|o.success&&o.changed&&o.target_verified);
    let restored=apply_v6s_dpi_stage(V6S_WIRED_PID,1,original); let restored_ok=restored.as_ref().is_ok_and(|o|o.success&&o.changed&&o.target_verified);
    let after=read_v6s_overview(Some(V6S_WIRED_PID)).ok().flatten(); let equal=after.is_some_and(|a|{let mut x=a.snapshot.clone();let mut y=before.snapshot.clone();x.report_types.clear();y.report_types.clear();x==y});
    println!("original={original} target={target} changed={changed_ok} restored={restored_ok} equalBaseline={equal}");
    if let Ok(o)=changed{println!("change: {}",o.message)};if let Ok(o)=restored{println!("restore: {}",o.message)}
    // Fifth storage slots remain editable even when firmware currently cycles only two.
    let stored=before.snapshot.dpi[2]; let new_stored=if stored==1700{1800}else{1700};
    let stored_edit=apply_v6s_dpi_stage(V6S_WIRED_PID,2,new_stored); let stored_edit_ok=stored_edit.as_ref().is_ok_and(|o|o.success&&o.changed&&o.target_verified&&o.overview.as_ref().is_some_and(|v|v.snapshot.dpi_stage_count==before.snapshot.dpi_stage_count));
    let stored_restore=apply_v6s_dpi_stage(V6S_WIRED_PID,2,stored); let stored_restore_ok=stored_restore.as_ref().is_ok_and(|o|o.success&&o.changed&&o.target_verified);
    println!("storageStage3 {stored}->{new_stored}: changed={stored_edit_ok} restored={stored_restore_ok}");
    let original_count=before.snapshot.dpi_stage_count;
    let count_up=set_v6s_dpi_stage_count(V6S_WIRED_PID,5); let count_up_ok=count_up.as_ref().is_ok_and(|o|o.success&&o.changed&&o.target_verified&&o.overview.as_ref().is_some_and(|v|v.snapshot.dpi_stage_count==5));
    let count_down=set_v6s_dpi_stage_count(V6S_WIRED_PID,original_count); let count_down_ok=count_down.as_ref().is_ok_and(|o|o.success&&o.changed&&o.target_verified&&o.overview.as_ref().is_some_and(|v|v.snapshot.dpi_stage_count==original_count));
    println!("enabledCount {original_count}->5->{original_count}: changed={count_up_ok} restored={count_down_ok}");
    let original_level=before.snapshot.active_dpi_level; let target_level=if original_level==2{3}else{2};
    let selected=select_v6s_dpi_stage(V6S_WIRED_PID,target_level); let selected_ok=selected.as_ref().is_ok_and(|o|o.success&&o.changed&&o.target_verified);
    let level_restored=select_v6s_dpi_stage(V6S_WIRED_PID,original_level); let level_restored_ok=level_restored.as_ref().is_ok_and(|o|o.success&&o.changed&&o.target_verified);
    // The selector intentionally expands enabled count to the chosen stage. For
    // qualification cleanup restore the complete original table (count=2).
    let cleanup=V6sLink::open(Some(V6S_WIRED_PID)).and_then(|link|link.write_dpi_table(&before.snapshot));
    std::thread::sleep(std::time::Duration::from_millis(350));
    let final_overview=read_v6s_overview(Some(V6S_WIRED_PID)).ok().flatten(); let final_equal=cleanup.is_ok()&&final_overview.is_some_and(|a|{let mut x=a.snapshot.clone();let mut y=before.snapshot.clone();x.report_types.clear();y.report_types.clear();x==y});
    println!("dpiLevel original={original_level} target={target_level} selected={selected_ok} restored={level_restored_ok} equalBaseline={final_equal}");
    if let Ok(o)=selected{println!("select: {}",o.message)};if let Ok(o)=level_restored{println!("level restore: {}",o.message)}
    if !(count_up_ok&&count_down_ok&&stored_edit_ok&&stored_restore_ok&&changed_ok&&restored_ok&&equal&&selected_ok&&level_restored_ok&&final_equal){std::process::exit(1)}
}
