//! Non-destructive verification of the catalog read-only discovery path.
//! Calls only open_catalog_readonly + read_snapshot; never invokes setters.

use huan_core::device::HuanHid;

fn main() {
    match HuanHid::open_catalog_readonly().and_then(|mut link| link.read_snapshot()) {
        Ok(snapshot) => println!("{}", serde_json::to_string_pretty(&snapshot).expect("serialize snapshot")),
        Err(error) => {
            eprintln!("catalog read-only snapshot failed: {error}");
            std::process::exit(1);
        }
    }
}
