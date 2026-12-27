//! Read-only service-level verification of the real cmd_read_macros /
//! cmd_refresh_device paths. Uses an isolated temporary data directory.

use huan_core::service::HubService;
use std::time::Instant;

fn main() {
    std::env::set_var("HUAN_HUB_SKIP_AUTOSTART", "1");
    let dir = std::env::temp_dir().join("wlhub-fix-verify-service");
    let t_open = Instant::now();
    let service = match HubService::open(dir, false) {
        Ok(service) => service,
        Err(err) => {
            println!("HubService::open failed in {:?}: {err}", t_open.elapsed());
            std::process::exit(2);
        }
    };
    println!("HubService::open: {:?}", t_open.elapsed());

    let t_refresh = Instant::now();
    match service.refresh_device() {
        Ok(state) => println!(
            "refresh_device: {:?} devices={} demo={}",
            t_refresh.elapsed(),
            state.devices.len(),
            state.settings.demo_mode
        ),
        Err(err) => println!("refresh_device failed in {:?}: {err}", t_refresh.elapsed()),
    }

    let t_macros = Instant::now();
    match service.read_macros(None) {
        Ok(slots) => {
            println!("read_macros: {:?} slots={}", t_macros.elapsed(), slots.len());
            for slot in slots {
                println!(
                    "  slot {}: name={:?} size={} steps={} editable={}",
                    slot.slot, slot.name, slot.size, slot.steps.len(), slot.editable
                );
            }
        }
        Err(err) => println!("read_macros failed in {:?}: {err}", t_macros.elapsed()),
    }
}
