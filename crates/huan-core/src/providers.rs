//! Small provider registry shared by command routing and future vendor adapters.
//!
//! Providers own device identity/capability validation and a transport adapter.
//! Storage, rules, runtime views and activity remain hub-level concerns.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProviderKind {
    Huan,
    Scyrox,
    Oyrein,
}

pub trait DeviceProvider: Send + Sync {
    fn kind(&self) -> ProviderKind;
    /// Whether this provider owns the persisted device id. The legacy Huan
    /// provider is the fallback owner for existing WLMouse records.
    fn owns_device_id(&self, id: &str) -> bool;
    fn owns_model_key(&self, model_key: &str) -> bool;
    fn profile_slots(&self) -> u8;
}

pub struct HuanProvider;
impl DeviceProvider for HuanProvider {
    fn kind(&self) -> ProviderKind { ProviderKind::Huan }
    fn owns_device_id(&self, id: &str) -> bool { !id.starts_with("scyrox-v6s-") && !id.starts_with("oyrein-") }
    fn owns_model_key(&self, key: &str) -> bool { crate::catalog::find_by_key(key).is_some() }
    fn profile_slots(&self) -> u8 { crate::models::PROFILE_COUNT }
}

pub struct ScyroxProvider;
impl DeviceProvider for ScyroxProvider {
    fn kind(&self) -> ProviderKind { ProviderKind::Scyrox }
    fn owns_device_id(&self, id: &str) -> bool { id == "scyrox-v6s-wired" || id == "scyrox-v6s-receiver" }
    fn owns_model_key(&self, key: &str) -> bool { key == crate::scyrox::V6S_MODEL_KEY }
    fn profile_slots(&self) -> u8 { 4 }
}

pub struct OyreinProvider;
impl DeviceProvider for OyreinProvider {
    fn kind(&self) -> ProviderKind { ProviderKind::Oyrein }
    fn owns_device_id(&self, id: &str) -> bool { id == crate::oyrein::OYREIN_DEVICE_ID }
    fn owns_model_key(&self, key: &str) -> bool { key == crate::oyrein::OYREIN_MODEL_KEY }
    fn profile_slots(&self) -> u8 { crate::oyrein::OYREIN_PROFILE_COUNT }
}

/// Registration is explicit and ordered; brand-specific providers precede the
/// legacy Huan fallback. Adding a brand adds one implementation and entry here.
pub static PROVIDERS: &[&dyn DeviceProvider] = &[&OyreinProvider, &ScyroxProvider, &HuanProvider];

/// Runtime-enumerated devices of non-Huan providers are not copied into the
/// persisted Huan catalog. Scene validation uses this allowlist so rules may
/// target a currently supported external device without inventing arbitrary
/// persisted IDs. Huan devices remain valid only through persisted records.
pub fn is_registered_external_device_id(id: &str) -> bool {
    PROVIDERS
        .iter()
        .copied()
        .any(|provider| provider.kind() != ProviderKind::Huan && provider.owns_device_id(id))
}

pub fn provider_for_device_id(id: &str) -> Option<&'static dyn DeviceProvider> {
    PROVIDERS.iter().copied().find(|provider| provider.owns_device_id(id))
}

pub fn provider_for_model_key(key: &str) -> Option<&'static dyn DeviceProvider> {
    PROVIDERS.iter().copied().find(|provider| provider.owns_model_key(key))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn v6s_and_legacy_devices_resolve_to_distinct_registered_providers() {
        assert_eq!(provider_for_device_id("scyrox-v6s-wired").unwrap().kind(), ProviderKind::Scyrox);
        assert_eq!(provider_for_device_id("scyrox-v6s-receiver").unwrap().kind(), ProviderKind::Scyrox);
        assert_eq!(provider_for_device_id("huan-0123").unwrap().kind(), ProviderKind::Huan);
        assert!(provider_for_device_id("scyrox-v6s-unknown").is_none());
        assert!(is_registered_external_device_id("scyrox-v6s-wired"));
        assert!(is_registered_external_device_id("scyrox-v6s-receiver"));
        assert!(!is_registered_external_device_id("scyrox-v6s-unknown"));
        assert!(!is_registered_external_device_id("huan-0123"));
        assert_eq!(provider_for_model_key("scyrox-v6s").unwrap().profile_slots(), 4);
        assert_eq!(provider_for_model_key("huan").unwrap().profile_slots(), 3);
        assert!(provider_for_model_key("unknown-vendor").is_none());
        assert_eq!(provider_for_device_id("oyrein-pong-zero").unwrap().kind(), ProviderKind::Oyrein);
        assert_eq!(provider_for_model_key("oyrein-pong-zero").unwrap().profile_slots(), 3);
        assert!(!is_registered_external_device_id("oyrein-pong-zero-other"));
    }
}
