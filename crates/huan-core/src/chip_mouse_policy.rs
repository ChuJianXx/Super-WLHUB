//! Static read-command candidates for the nine 2.4G Chip USB mouse images.
//!
//! Evidence: wl-re/notes/FW_CHIP_MICE_PROTOCOL.md (Round8 and Round12 addenda),
//! scripts/fw_chip_round8.py, fw_chip_group0_82_crosscheck.py and
//! analysis/chip_mice_summary.json (wl-re.chip-mice-summary.v3).
//! These are command-dispatch semantics recovered from application buffer B.
//! Round8 correction: Feature SET (wValueHi=3) uses the descriptor triple whose
//! data pointer is B directly; completion only sets pending and B[0]=A0. The
//! separate node staging for wValueHi=2 belongs to Output, not Feature. Entry
//! into B is therefore statically established, while receiver forwarding,
//! hardware side effects and real-device responses remain unverified. No
//! candidate is admitted to real runtime writes here.
//! Round12 correction: group0 0x82 is a READ from model-information staging to
//! the response; the earlier reversed classification was wrong. Paired low
//! 0x02 writes staging and marks it dirty. Public WLMouse production code names
//! the read serial/unit identity; actual text and pairing behavior come from
//! runtime responses.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChipMouseVariant {
    /// MAX, X PRO, SWORD X, YING, STRIDER, MINI PRO: same read opcode sets.
    FullCommon,
    /// MIAO: full sets plus group0 read 0x95 (and a B-path low 0x15 write not admitted here).
    Miao,
    /// MINI and BEAST X: compact branch, group1 lacks candidate read 0x8E.
    Compact,
}

impl ChipMouseVariant {
    pub const fn label(self) -> &'static str {
        match self {
            Self::FullCommon => "chip_mouse_full_common",
            Self::Miao => "chip_mouse_miao",
            Self::Compact => "chip_mouse_compact",
        }
    }
}

pub fn variant_for_model(model_key: &str) -> Option<ChipMouseVariant> {
    match model_key {
        "beast-max" | "beast-x-pro" | "sword-x" | "ying" | "strider" | "beast-mini-pro" => {
            Some(ChipMouseVariant::FullCommon)
        }
        "beast-miao" => Some(ChipMouseVariant::Miao),
        "beast-mini" | "beast-x" => Some(ChipMouseVariant::Compact),
        _ => None,
    }
}

// Group0 0x82 is a read; its low paired 0x02 is a write and stays excluded.
// Exclude no-op high opcodes group2 0x83, group3 0x82 (absent) and group4 0x82.
const G0_COMMON: &[u8] = &[0x80, 0x81, 0x82, 0x83, 0x84, 0x85, 0x86, 0x87, 0x88, 0x89, 0x8A, 0x8E];
const G0_MIAO: &[u8] = &[0x80, 0x81, 0x82, 0x83, 0x84, 0x85, 0x86, 0x87, 0x88, 0x89, 0x8A, 0x8E, 0x95];
const G1_FULL: &[u8] = &[0x80, 0x81, 0x82, 0x83, 0x84, 0x85, 0x86, 0x87, 0x88, 0x89, 0x8A, 0x8B, 0x8C, 0x8D, 0x8E, 0x93, 0x94];
const G1_COMPACT: &[u8] = &[0x80, 0x81, 0x82, 0x83, 0x84, 0x85, 0x86, 0x87, 0x88, 0x89, 0x8A, 0x8B, 0x8C, 0x8D, 0x93, 0x94];
const G2_READ: &[u8] = &[0x80, 0x81, 0x82];
const G3_READ: &[u8] = &[0x80, 0x81];
const G4_READ: &[u8] = &[0x80, 0x81, 0x83, 0x84, 0x85, 0x86];

/// Candidate read opcodes for a declared command group, or None for unknown
/// model/group. The result is statically recovered; runtime gating is separate.
pub fn candidate_read_opcodes(model_key: &str, group: u8) -> Option<&'static [u8]> {
    let variant = variant_for_model(model_key)?;
    match group {
        0 => Some(match variant {
            ChipMouseVariant::Miao => G0_MIAO,
            _ => G0_COMMON,
        }),
        1 => Some(match variant {
            ChipMouseVariant::Compact => G1_COMPACT,
            _ => G1_FULL,
        }),
        2 => Some(G2_READ),
        3 => Some(G3_READ),
        4 => Some(G4_READ),
        _ => None,
    }
}

pub fn is_candidate_read(model_key: &str, group: u8, opcode: u8) -> bool {
    candidate_read_opcodes(model_key, group)
        .map(|opcodes| opcodes.contains(&opcode))
        .unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::adapter_policy::{all_model_policies, FirmwarePlatform};
    use crate::catalog;

    const NINE: [&str; 9] = [
        "beast-miao", "strider", "ying", "sword-x", "beast-mini",
        "beast-mini-pro", "beast-max", "beast-x", "beast-x-pro",
    ];

    #[test]
    fn exactly_the_nine_chip_mouse_policies_have_variants() {
        for model in catalog::all_models() {
            let expected = NINE.contains(&model.key.as_str());
            assert_eq!(variant_for_model(&model.key).is_some(), expected, "{}", model.key);
        }
        for key in NINE {
            let policy = crate::adapter_policy::policy_for_key(key).unwrap();
            assert_eq!(policy.wired_platforms, [FirmwarePlatform::TwogPointFourChip]);
        }
        assert_eq!(all_model_policies().iter().filter(|p| variant_for_model(p.model_key).is_some()).count(), 9);
        assert!(variant_for_model("beast-g").is_none());
        assert!(variant_for_model("huan").is_none());
        assert!(variant_for_model("unknown").is_none());
    }

    #[test]
    fn group0_information_read_0x82_is_included_and_only_miao_adds_0x95() {
        for key in NINE {
            assert!(is_candidate_read(key, 0, 0x82), "{key}");
            assert!(!is_candidate_read(key, 0, 0x02), "{key}");
            assert!(is_candidate_read(key, 0, 0x80));
            assert!(is_candidate_read(key, 0, 0x81));
            assert!(is_candidate_read(key, 0, 0x83));
            assert!(is_candidate_read(key, 0, 0x8E));
            assert!(!is_candidate_read(key, 0, 0x00));
            assert!(!is_candidate_read(key, 0, 0x15));
            assert_eq!(is_candidate_read(key, 0, 0x95), key == "beast-miao", "{key}");
        }
        assert_eq!(G0_MIAO.len(), G0_COMMON.len() + 1);
    }

    #[test]
    fn compact_branch_lacks_group1_0x8e_while_full_and_miao_keep_it() {
        for key in NINE {
            let compact = matches!(key, "beast-mini" | "beast-x");
            assert_eq!(is_candidate_read(key, 1, 0x8E), !compact, "{key}");
            for opcode in [0x80, 0x81, 0x82, 0x8D, 0x93, 0x94] {
                assert!(is_candidate_read(key, 1, opcode), "{key}/{opcode:02X}");
            }
            for opcode in [0x00, 0x0D, 0x13, 0x14, 0x8F, 0x92, 0x95] {
                assert!(!is_candidate_read(key, 1, opcode), "{key}/{opcode:02X}");
            }
        }
    }

    #[test]
    fn noops_and_write_only_groups_are_not_candidate_reads() {
        for key in NINE {
            for group in [2, 3, 4] {
                for &opcode in candidate_read_opcodes(key, group).unwrap() {
                    assert_ne!(opcode & 0x80, 0);
                    assert!(is_candidate_read(key, group, opcode));
                }
            }
            assert!(!is_candidate_read(key, 2, 0x83));
            assert!(!is_candidate_read(key, 3, 0x82));
            assert!(!is_candidate_read(key, 4, 0x82));
            assert!(!is_candidate_read(key, 5, 0x80));
            assert!(!is_candidate_read(key, 2, 0x00));
            assert!(candidate_read_opcodes(key, 0xFF).is_none());
        }
    }
}
