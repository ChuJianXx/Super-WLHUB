use huan_core::models::{AppSettings, ProfileMeta, ProfileSettings};

fn main() {
    eprintln!("step 0");
    let settings = AppSettings::default();
    eprintln!("step 1: {settings:?}");
    let meta = ProfileMeta::defaults();
    eprintln!("step 2: {meta:?}");
    let profile = ProfileSettings::default_for(1);
    eprintln!("step 3: {profile:?}");
}
