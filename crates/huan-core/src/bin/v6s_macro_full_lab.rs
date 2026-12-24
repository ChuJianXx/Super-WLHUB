//! Reversible end-to-end macro qualification for the current V6S branch.
//! Requires `--allow-write --pid 000b|000c`; refuses non-default state.
use huan_core::scyrox::{
    apply_v6s_button_action, apply_v6s_macro_binding, create_v6s_macro, delete_v6s_macro,
    read_v6s_overview, replace_v6s_macro, V6sButtonAction, V6sMacroEvent, V6sSnapshot,
    V6S_RECEIVER_PID, V6S_WIRED_PID,
};

fn normalized(mut snapshot: V6sSnapshot) -> V6sSnapshot {
    snapshot.report_types.clear();
    snapshot.button_mappings.sort_by_key(|entry| entry.key);
    snapshot
}

fn run(pid: u16) -> Result<(), String> {
    let baseline = read_v6s_overview(Some(pid))
        .map_err(|error| error.to_string())?
        .ok_or("device not found")?;
    if baseline.snapshot.active_profile_index != 1
        || !baseline.snapshot.macros[2].events.is_empty()
        || !baseline.snapshot.button_mappings.iter().any(|entry| {
            entry.key == 1 && entry.action == V6sButtonAction::Mouse { action: 1 }
        })
    {
        return Err("guard requires active profile index 1, empty macro slot 2 and right-click default".into());
    }
    let baseline = normalized(baseline.snapshot);

    let events = vec![
        V6sMacroEvent { code: 1, state: 0xa1, delay: 40 },
        V6sMacroEvent { code: 6, state: 1, delay: 55 },
        V6sMacroEvent { code: 6, state: 0, delay: 20 },
        V6sMacroEvent { code: 1, state: 0xa0, delay: 15 },
        V6sMacroEvent { code: 0, state: 0xb1, delay: 10 },
        V6sMacroEvent { code: 0, state: 0xb0, delay: 0 },
    ];
    let created = create_v6s_macro(pid, 2, "全功能验收", &events).map_err(|error| error.to_string())?;
    let create_ok = created.success
        && created.changed
        && created.target_verified
        && created.overview.as_ref().is_some_and(|overview| {
            overview.snapshot.macros[2].name == "全功能验收"
                && overview.snapshot.macros[2].events == events
        });
    println!("create success={} changed={} verified={} msg={}", created.success, created.changed, created.target_verified, created.message);
    if !create_ok {
        return Err("create verification failed".into());
    }

    let bound = apply_v6s_macro_binding(pid, 1, 2, 4, 3).map_err(|error| error.to_string())?;
    let bind_ok = bound.success
        && bound.changed
        && bound.target_verified
        && bound.overview.as_ref().is_some_and(|overview| {
            overview.snapshot.macros[2].events == events
                && overview.snapshot.button_mappings.iter().any(|entry| {
                    entry.key == 1
                        && entry.action == V6sButtonAction::Macro { mode: 4, count: 3, slot: 2 }
                })
        });
    println!("bind success={} changed={} verified={} msg={}", bound.success, bound.changed, bound.target_verified, bound.message);
    if !bind_ok {
        return Err("macro binding verification failed".into());
    }

    let delays = [25, 46, 23, 48, 27, 39, 25, 42, 33, 38, 25, 38, 25, 42, 29, 0];
    let many: Vec<_> = delays
        .iter()
        .enumerate()
        .map(|(index, delay)| V6sMacroEvent {
            code: 4,
            state: if index % 2 == 0 { 1 } else { 0 },
            delay: *delay,
        })
        .collect();
    let replaced = replace_v6s_macro(pid, 2, "覆盖验收", &many).map_err(|error| error.to_string())?;
    let replace_ok = replaced.success
        && replaced.changed
        && replaced.target_verified
        && replaced.overview.as_ref().is_some_and(|overview| {
            overview.snapshot.macros[2].name == "覆盖验收"
                && overview.snapshot.macros[2].events == many
                && overview.snapshot.button_mappings.iter().any(|entry| {
                    entry.key == 1
                        && entry.action == V6sButtonAction::Macro { mode: 4, count: 3, slot: 2 }
                })
        });
    println!("replace success={} changed={} verified={} msg={}", replaced.success, replaced.changed, replaced.target_verified, replaced.message);
    if !replace_ok {
        return Err("16-event overwrite while bound failed".into());
    }

    let rebound = apply_v6s_macro_binding(pid, 1, 2, 1, 1).map_err(|error| error.to_string())?;
    let rebind_ok = rebound.success
        && rebound.changed
        && rebound.target_verified
        && rebound.overview.as_ref().is_some_and(|overview| {
            overview.snapshot.button_mappings.iter().any(|entry| {
                entry.key == 1
                    && entry.action == V6sButtonAction::Macro { mode: 1, count: 1, slot: 2 }
            })
        });
    println!("rebind-mode1 success={} changed={} verified={} msg={}", rebound.success, rebound.changed, rebound.target_verified, rebound.message);
    if !rebind_ok {
        return Err("rebinding mode1 verification failed".into());
    }

    let unbound = apply_v6s_button_action(pid, 1, V6sButtonAction::Mouse { action: 1 })
        .map_err(|error| error.to_string())?;
    let unbind_ok = unbound.success
        && unbound.changed
        && unbound.target_verified
        && unbound.overview.as_ref().is_some_and(|overview| {
            overview.snapshot.macros[2].events == many
                && overview.snapshot.button_mappings.iter().any(|entry| {
                    entry.key == 1 && entry.action == V6sButtonAction::Mouse { action: 1 }
                })
        });
    println!("unbind success={} changed={} verified={} msg={}", unbound.success, unbound.changed, unbound.target_verified, unbound.message);
    if !unbind_ok {
        return Err("unbinding macro while keeping macro failed".into());
    }

    let deleted = delete_v6s_macro(pid, 2).map_err(|error| error.to_string())?;
    let delete_ok = deleted.success && deleted.changed && deleted.target_verified;
    println!("delete success={} changed={} verified={} msg={}", deleted.success, deleted.changed, deleted.target_verified, deleted.message);
    if !delete_ok {
        return Err("macro delete verification failed".into());
    }
    let after = read_v6s_overview(Some(pid))
        .map_err(|error| error.to_string())?
        .ok_or("device disappeared")?;
    let equal = normalized(after.snapshot) == baseline;
    println!("pid={pid:04X} create={create_ok} bind={bind_ok} replace={replace_ok} rebind={rebind_ok} unbind={unbind_ok} delete={delete_ok} equalBaseline={equal}");
    if !equal {
        return Err("final snapshot differs from baseline".into());
    }
    Ok(())
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if !args.iter().any(|arg| arg == "--allow-write") {
        eprintln!("requires --allow-write --pid 000b|000c");
        std::process::exit(2);
    }
    let pid = args
        .iter()
        .position(|arg| arg == "--pid")
        .and_then(|index| args.get(index + 1))
        .and_then(|value| u16::from_str_radix(value.trim_start_matches("0x"), 16).ok());
    let Some(pid @ (V6S_WIRED_PID | V6S_RECEIVER_PID)) = pid else {
        eprintln!("--pid must be 000b or 000c");
        std::process::exit(2);
    };
    if let Err(error) = run(pid) {
        eprintln!("macro full lab failed: {error}; attempting cleanup");
        let _ = apply_v6s_button_action(pid, 1, V6sButtonAction::Mouse { action: 1 });
        let _ = delete_v6s_macro(pid, 2);
        std::process::exit(1);
    }
}
