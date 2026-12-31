//! Static firmware-family evidence and conservative runtime rollout policy.
//!
//! Catalog capabilities describe what the official HUB exposes for each model.
//! They do not prove that this offline HUB has verified every transport. This
//! module keeps those two facts separate and is the single source consulted by
//! real-device write gates.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FirmwarePlatform {
    /// Old ARM Thumb mouse application, vendor target name starts with "2.4G Chip".
    TwogPointFourChip,
    /// RV32IC receiver/mouse implementation; normal mode is an RF bridge.
    Legacy305,
    /// ARM Thumb nRF5 SDK/nrfx companion image. Deep SWORD reachability analysis
    /// found event consumers but no USB device initialization; symbols may be
    /// link residue. Other eight images have shallower coverage; no host HID
    /// descriptor or command map is admitted from this evidence.
    Nrf54N52Sdk820,
    /// nRF54H CPUAPP/CPURAD images; CPURAD is the USB HID endpoint.
    Nrf54H,
    Nrf54L15,
    Nrf54L05,
    Nrf54LM20,
    /// BEAST X V2 receiver display/UI coprocessor, not the USB HID endpoint.
    Mh2435,
}

impl FirmwarePlatform {
    pub const fn label(self) -> &'static str {
        match self {
            Self::TwogPointFourChip => "2.4G_Chip",
            Self::Legacy305 => "legacy_305_rv32",
            Self::Nrf54N52Sdk820 => "legacy_820_nrf52_sdk",
            Self::Nrf54H => "nRF54H_cpuapp_cpurad",
            Self::Nrf54L15 => "nRF54L15",
            Self::Nrf54L05 => "nRF54L05",
            Self::Nrf54LM20 => "nRF54LM20",
            Self::Mh2435 => "MH2435_display_coprocessor",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SnapshotRollout {
    /// Complete snapshot has been exercised on physical hardware in this project.
    Verified,
    /// Official new-protocol command family, backed by the installed official
    /// catalog and corroborated by public WLMouse protocol implementations.
    ProtocolSupported,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WriteRollout {
    /// Existing verified device path; each operation still keeps its own guards.
    VerifiedHuanOnly,
    /// Protocol-supported configuration/macro operations with official capability
    /// limits, pre-write backup and readback verification. This does not grant
    /// receiver image writes to models without that capability.
    ProtocolSupported,
    /// Read-only discovery only; real mutation paths must refuse before HID open.
    Withheld,
}

pub struct ModelAdapterPolicy {
    pub model_key: &'static str,
    /// Firmware families observed for the wired product PID in vendor packages.
    pub wired_platforms: &'static [FirmwarePlatform],
    /// Firmware families observed for receiver packages serving this product line.
    pub receiver_platforms: &'static [FirmwarePlatform],
    /// Static protocol reports; this is evidence coverage, not runtime success.
    pub firmware_evidence: &'static str,
    pub snapshot_rollout: SnapshotRollout,
    pub write_rollout: WriteRollout,
}

// Keep this table in the same order as catalog::all_models(). File-level vendor
// names and PIDs are reconciled in docs/MODEL_ADAPTATION_MATRIX.md and
// wl-re/manifests/firmware-images.json.
const POLICIES: &[ModelAdapterPolicy] = &[
    ModelAdapterPolicy {
        model_key: "huan-m",
        wired_platforms: &[FirmwarePlatform::Nrf54H],
        receiver_platforms: &[FirmwarePlatform::Nrf54H],
        firmware_evidence: "FW_HUAN54_PROTOCOL.md; FW_NORDIC_L_PROTOCOL.md",
        snapshot_rollout: SnapshotRollout::ProtocolSupported,
        write_rollout: WriteRollout::ProtocolSupported,
    },
    ModelAdapterPolicy {
        model_key: "huan",
        wired_platforms: &[FirmwarePlatform::Nrf54H],
        receiver_platforms: &[FirmwarePlatform::Nrf54H],
        firmware_evidence: "FW_HUAN54_PROTOCOL.md; FW_NORDIC_L_PROTOCOL.md",
        snapshot_rollout: SnapshotRollout::Verified,
        write_rollout: WriteRollout::VerifiedHuanOnly,
    },
    ModelAdapterPolicy {
        model_key: "beast-x-v2",
        wired_platforms: &[FirmwarePlatform::Nrf54LM20],
        receiver_platforms: &[FirmwarePlatform::Nrf54LM20],
        firmware_evidence: "wl-re/notes/FW_NORDIC_L_PROTOCOL.md; FW_NORDIC_L_512_CHANNEL_ADDENDUM.md; EXTERNAL_WLMOUSE_CROSS_REFERENCE.md",
        snapshot_rollout: SnapshotRollout::ProtocolSupported,
        write_rollout: WriteRollout::ProtocolSupported,
    },
    legacy_bridged("beast-miao"),
    legacy_bridged("strider"),
    legacy_bridged("ying"),
    legacy_bridged("sword-x"),
    legacy_bridged("beast-mini"),
    legacy_bridged("beast-mini-pro"),
    legacy_bridged("beast-max"),
    legacy_bridged("beast-x"),
    legacy_bridged("beast-x-pro"),
    ModelAdapterPolicy {
        model_key: "beast-g",
        wired_platforms: &[FirmwarePlatform::Legacy305, FirmwarePlatform::Nrf54L15],
        receiver_platforms: &[FirmwarePlatform::Legacy305, FirmwarePlatform::Nrf54L05],
        firmware_evidence: "FW_LEGACY_305_820_PROTOCOL.md; FW_NORDIC_L_PROTOCOL.md",
        snapshot_rollout: SnapshotRollout::ProtocolSupported,
        write_rollout: WriteRollout::ProtocolSupported,
    },
];

const fn legacy_bridged(model_key: &'static str) -> ModelAdapterPolicy {
    ModelAdapterPolicy {
        model_key,
        wired_platforms: &[FirmwarePlatform::TwogPointFourChip],
        receiver_platforms: &[
            FirmwarePlatform::Legacy305,
            FirmwarePlatform::Nrf54N52Sdk820,
        ],
        firmware_evidence: "FW_LEGACY_305_820_PROTOCOL.md",
        snapshot_rollout: SnapshotRollout::ProtocolSupported,
        write_rollout: WriteRollout::ProtocolSupported,
    }
}

pub fn all_model_policies() -> &'static [ModelAdapterPolicy] {
    POLICIES
}

pub fn policy_for_key(model_key: &str) -> Option<&'static ModelAdapterPolicy> {
    POLICIES.iter().find(|policy| policy.model_key == model_key)
}

pub fn real_writes_allowed(model_key: &str) -> bool {
    // Oyrein uses its own provider/bridge and must never be opened by the
    // Huan mutation commands, even if a compatible record were injected.
    if model_key == crate::oyrein::OYREIN_MODEL_KEY {
        return false;
    }
    matches!(
        policy_for_key(model_key).map(|policy| policy.write_rollout),
        Some(WriteRollout::VerifiedHuanOnly | WriteRollout::ProtocolSupported)
    )
}

/// Which firmware CPU owns the USB protocol endpoint for a transport link.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FirmwareEndpoint {
    Mouse,
    Receiver,
}

/// Statically recovered group-0 GET handlers for a specific (platform, endpoint).
///
/// This is deliberately narrower than a model feature list: a HID command is
/// admitted only when the firmware image for that exact platform and role
/// dispatches it. Opcode meanings also differ across platforms, so callers
/// must pass both dimensions and never flatten them into `command >= 0x80`.
pub struct Group0ReadSurface {
    pub platform: FirmwarePlatform,
    pub endpoint: FirmwareEndpoint,
    pub get_opcodes: &'static [u8],
    pub evidence: &'static str,
}

const NORDIC_L_EVIDENCE: &str = "wl-re/analysis/nordic_l_static_summary.json; wl-re/notes/FW_NORDIC_L_PROTOCOL.md";
const HUAN_H_EVIDENCE: &str = "wl-re/scripts/artifacts/huan54-summary.json; wl-re/notes/FW_HUAN54_PROTOCOL.md";

const GROUP0_READ_SURFACES: &[Group0ReadSurface] = &[
    Group0ReadSurface {
        platform: FirmwarePlatform::Nrf54LM20,
        endpoint: FirmwareEndpoint::Receiver,
        get_opcodes: &[0x80, 0x81, 0x82, 0x85, 0x8A, 0x8B, 0x8C, 0x95, 0x9D, 0xA6],
        evidence: NORDIC_L_EVIDENCE,
    },
    Group0ReadSurface {
        platform: FirmwarePlatform::Nrf54LM20,
        endpoint: FirmwareEndpoint::Mouse,
        get_opcodes: &[0x80, 0x81, 0x82, 0x83, 0x85, 0x86, 0x87, 0x88, 0x8A, 0x8E, 0x95, 0x9B, 0x9C, 0x9D, 0xA4, 0xA6],
        evidence: NORDIC_L_EVIDENCE,
    },
    Group0ReadSurface {
        platform: FirmwarePlatform::Nrf54L15,
        endpoint: FirmwareEndpoint::Mouse,
        get_opcodes: &[0x80, 0x81, 0x82, 0x83, 0x85, 0x86, 0x87, 0x88, 0x8A, 0x8E, 0x8F, 0x95, 0x9B, 0x9C, 0x9D],
        evidence: NORDIC_L_EVIDENCE,
    },
    Group0ReadSurface {
        platform: FirmwarePlatform::Nrf54L05,
        endpoint: FirmwareEndpoint::Receiver,
        get_opcodes: &[0x80, 0x81, 0x82, 0x85, 0x8A, 0x8B, 0x8C, 0x95],
        evidence: NORDIC_L_EVIDENCE,
    },
    Group0ReadSurface {
        platform: FirmwarePlatform::Nrf54H,
        endpoint: FirmwareEndpoint::Receiver,
        get_opcodes: &[0x80, 0x81, 0x82, 0x8A, 0x8B, 0x8C, 0x95, 0x9D],
        evidence: HUAN_H_EVIDENCE,
    },
];

pub fn group0_read_surface(
    platform: FirmwarePlatform,
    endpoint: FirmwareEndpoint,
) -> Option<&'static Group0ReadSurface> {
    GROUP0_READ_SURFACES
        .iter()
        .find(|surface| surface.platform == platform && surface.endpoint == endpoint)
}

/// Static dispatch candidate check for a known group-0 GET command.
/// Unknown platform/role pairs and all SET/high-bit-clear opcodes return false.
/// Admission here is specific to the tables below. Chip mouse group0 0x82 was
/// rechecked against nine raw handlers and public production code: it reads
/// model-information staging, while low 0x02 writes staging and is excluded.
pub fn group0_get_whitelisted(
    platform: FirmwarePlatform,
    endpoint: FirmwareEndpoint,
    opcode: u8,
) -> bool {
    group0_read_surface(platform, endpoint)
        .map(|surface| surface.get_opcodes.contains(&opcode))
        .unwrap_or(false)
}

pub struct UncataloguedTarget {
    pub transport_pid: u16,
    pub device_pid: u16,
    pub platform: FirmwarePlatform,
    pub note: &'static str,
}

/// Hardware with no admitted USB protocol remains outside discovery. V2 was
/// promoted to the catalog after public 64-byte main-channel protocol evidence
/// was cross-checked against local LM20 firmware. MH2435 is a screen
/// coprocessor, not a standalone USB target, so it does not belong here.
pub const UNCATALOGUED_TARGETS: &[UncataloguedTarget] = &[];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog;

    #[test]
    fn every_catalog_model_has_exactly_one_policy_with_matching_transport_pids() {
        assert_eq!(POLICIES.len(), 13);
        assert_eq!(catalog::all_models().len(), 13);
        for model in catalog::all_models() {
            let matches: Vec<_> = POLICIES.iter().filter(|policy| policy.model_key == model.key).collect();
            assert_eq!(matches.len(), 1, "policy cardinality for {}", model.key);
            let policy = matches[0];
            assert!(!policy.wired_platforms.is_empty(), "{} wired platform", model.key);
            assert!(!policy.receiver_platforms.is_empty(), "{} receiver platform", model.key);
            assert!(!policy.firmware_evidence.is_empty(), "{} evidence", model.key);
            assert!(catalog::find_by_wired_pid(model.pid_wired).is_some());
            assert!(catalog::find_by_receiver_pid(model.pid_receiver_8k).iter().any(|found| found.key == model.key));
        }
        for policy in POLICIES {
            assert!(catalog::find_by_key(policy.model_key).is_some(), "stale policy {}", policy.model_key);
        }
    }

    #[test]
    fn rollout_enables_official_catalog_protocol_and_keeps_unknowns_closed() {
        for policy in POLICIES {
            assert!(real_writes_allowed(policy.model_key), "{}", policy.model_key);
            assert_eq!(policy.write_rollout == WriteRollout::VerifiedHuanOnly, policy.model_key == "huan");
            assert_eq!(policy.snapshot_rollout == SnapshotRollout::Verified, policy.model_key == "huan");
            if policy.model_key != "huan" {
                assert_eq!(policy.write_rollout, WriteRollout::ProtocolSupported);
                assert_eq!(policy.snapshot_rollout, SnapshotRollout::ProtocolSupported);
            }
        }
        assert!(!real_writes_allowed("unknown"));
        assert!(!real_writes_allowed("HUAN"));
    }

    #[test]
    fn platform_split_matches_final_firmware_inventory() {
        let bridged: Vec<_> = POLICIES
            .iter()
            .filter(|policy| policy.wired_platforms == [FirmwarePlatform::TwogPointFourChip])
            .collect();
        assert_eq!(bridged.len(), 9);
        assert!(bridged.iter().all(|policy| policy.receiver_platforms == [
            FirmwarePlatform::Legacy305,
            FirmwarePlatform::Nrf54N52Sdk820,
        ]));
        let g = policy_for_key("beast-g").unwrap();
        assert_eq!(g.wired_platforms, [FirmwarePlatform::Legacy305, FirmwarePlatform::Nrf54L15]);
        assert_eq!(g.receiver_platforms, [FirmwarePlatform::Legacy305, FirmwarePlatform::Nrf54L05]);
        assert_eq!(policy_for_key("huan").unwrap().wired_platforms, [FirmwarePlatform::Nrf54H]);
        assert_eq!(policy_for_key("huan-m").unwrap().wired_platforms, [FirmwarePlatform::Nrf54H]);
        let v2 = policy_for_key("beast-x-v2").unwrap();
        assert_eq!(v2.wired_platforms, [FirmwarePlatform::Nrf54LM20]);
        assert_eq!(v2.receiver_platforms, [FirmwarePlatform::Nrf54LM20]);
    }

    #[test]
    fn beast_x_v2_is_promoted_and_unregistered_models_stay_closed() {
        let v2 = catalog::find_by_key("beast-x-v2").unwrap();
        assert_eq!(v2.pid_wired, 0xA857);
        assert_eq!(v2.pid_receiver_8k, 0xA856);
        assert_eq!(catalog::find_by_wired_pid(0xA857).unwrap().key, "beast-x-v2");
        assert_eq!(catalog::find_by_receiver_pid(0xA856)[0].key, "beast-x-v2");
        assert!(real_writes_allowed("beast-x-v2"));
        assert!(UNCATALOGUED_TARGETS.is_empty());
        assert!(catalog::find_by_key("beast-x-v2-pro").is_none());
    }

    #[test]
    fn group0_read_surfaces_match_final_handler_evidence_exactly() {
        use FirmwareEndpoint::{Mouse, Receiver};
        use FirmwarePlatform::{Nrf54H, Nrf54L05, Nrf54L15, Nrf54LM20};
        assert_eq!(
            group0_read_surface(Nrf54LM20, Receiver).unwrap().get_opcodes,
            [0x80, 0x81, 0x82, 0x85, 0x8A, 0x8B, 0x8C, 0x95, 0x9D, 0xA6]
        );
        assert_eq!(
            group0_read_surface(Nrf54LM20, Mouse).unwrap().get_opcodes,
            [0x80, 0x81, 0x82, 0x83, 0x85, 0x86, 0x87, 0x88, 0x8A, 0x8E, 0x95, 0x9B, 0x9C, 0x9D, 0xA4, 0xA6]
        );
        assert_eq!(
            group0_read_surface(Nrf54L15, Mouse).unwrap().get_opcodes,
            [0x80, 0x81, 0x82, 0x83, 0x85, 0x86, 0x87, 0x88, 0x8A, 0x8E, 0x8F, 0x95, 0x9B, 0x9C, 0x9D]
        );
        assert_eq!(
            group0_read_surface(Nrf54L05, Receiver).unwrap().get_opcodes,
            [0x80, 0x81, 0x82, 0x85, 0x8A, 0x8B, 0x8C, 0x95]
        );
        assert_eq!(
            group0_read_surface(Nrf54H, Receiver).unwrap().get_opcodes,
            [0x80, 0x81, 0x82, 0x8A, 0x8B, 0x8C, 0x95, 0x9D]
        );
    }

    #[test]
    fn group0_whitelist_is_role_specific_and_never_admits_set_commands() {
        use FirmwareEndpoint::{Mouse, Receiver};
        use FirmwarePlatform::{Legacy305, Mh2435, Nrf54H, Nrf54L05, Nrf54L15, Nrf54LM20, Nrf54N52Sdk820, TwogPointFourChip};
        assert!(group0_get_whitelisted(Nrf54LM20, Receiver, 0xA6));
        assert!(!group0_get_whitelisted(Nrf54L05, Receiver, 0xA6));
        assert!(!group0_get_whitelisted(Nrf54LM20, Mouse, 0x8B));
        assert!(group0_get_whitelisted(Nrf54L15, Mouse, 0x8F));
        assert!(!group0_get_whitelisted(Nrf54LM20, Mouse, 0x8F));
        assert!(!group0_get_whitelisted(Nrf54H, Receiver, 0x85));
        assert!(group0_get_whitelisted(Nrf54H, Receiver, 0x81));
        assert!(!group0_get_whitelisted(Nrf54L15, Receiver, 0x81));
        assert!(!group0_get_whitelisted(Nrf54LM20, Receiver, 0x00));
        for surface in GROUP0_READ_SURFACES {
            for &opcode in surface.get_opcodes {
                assert_ne!(opcode & 0x80, 0, "SET opcode in read surface");
                assert!(group0_get_whitelisted(surface.platform, surface.endpoint, opcode));
            }
        }
        for platform in [TwogPointFourChip, Legacy305, Nrf54N52Sdk820, Mh2435] {
            for endpoint in [Mouse, Receiver] {
                assert!(group0_read_surface(platform, endpoint).is_none(), "{platform:?}/{endpoint:?}");
                assert!(!group0_get_whitelisted(platform, endpoint, 0x81));
            }
        }
    }
}
