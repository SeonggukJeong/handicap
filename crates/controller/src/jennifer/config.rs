use std::collections::HashSet;

use serde::{Deserialize, Serialize};

pub const MAX_DOMAIN_IDS: usize = 64;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct JenniferRunConfig {
    pub targets: Vec<JenniferTarget>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct JenniferTarget {
    pub connection_id: i64,
    pub mode: TargetMode,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub domain_ids: Vec<i64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TargetMode {
    All,
    Selected,
}

/// 실패하면 사용자에게 보일 한국어 사유.
pub fn validate(cfg: &JenniferRunConfig) -> Result<(), String> {
    let [target] = cfg.targets.as_slice() else {
        return Err("Jennifer 수집 대상은 정확히 1개여야 합니다".into());
    };
    match target.mode {
        TargetMode::All => {
            if !target.domain_ids.is_empty() {
                return Err("모든 도메인을 고르면 도메인 번호를 함께 보낼 수 없습니다".into());
            }
        }
        TargetMode::Selected => {
            let ids = &target.domain_ids;
            if ids.is_empty() {
                return Err("도메인을 하나 이상 골라야 합니다".into());
            }
            if ids.len() > MAX_DOMAIN_IDS {
                return Err(format!(
                    "도메인은 최대 {MAX_DOMAIN_IDS}개까지 고를 수 있습니다"
                ));
            }
            let unique: HashSet<i64> = ids.iter().copied().collect();
            if unique.len() != ids.len() {
                return Err("같은 도메인을 두 번 고를 수 없습니다".into());
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::runs::Profile;

    fn cfg(mode: TargetMode, ids: Vec<i64>) -> JenniferRunConfig {
        JenniferRunConfig {
            targets: vec![JenniferTarget {
                connection_id: 1,
                mode,
                domain_ids: ids,
            }],
        }
    }

    fn base_profile() -> serde_json::Value {
        serde_json::json!({"vus": 1, "duration_seconds": 1})
    }

    #[test]
    fn selected_one_domain_ok() {
        assert!(validate(&cfg(TargetMode::Selected, vec![10000])).is_ok());
    }

    #[test]
    fn all_without_ids_ok() {
        assert!(validate(&cfg(TargetMode::All, vec![])).is_ok());
    }

    #[test]
    fn targets_must_be_exactly_one() {
        assert!(validate(&JenniferRunConfig { targets: vec![] }).is_err());
        let one = cfg(TargetMode::All, vec![]).targets.remove(0);
        let two = JenniferRunConfig {
            targets: vec![one.clone(), one],
        };
        assert!(validate(&two).is_err());
    }

    #[test]
    fn selected_needs_ids() {
        assert!(validate(&cfg(TargetMode::Selected, vec![])).is_err());
    }

    #[test]
    fn selected_rejects_65_ids() {
        let ok: Vec<i64> = (1..=64).collect();
        let bad: Vec<i64> = (1..=65).collect();
        assert!(validate(&cfg(TargetMode::Selected, ok)).is_ok());
        assert!(validate(&cfg(TargetMode::Selected, bad)).is_err());
    }

    #[test]
    fn selected_rejects_duplicate_ids() {
        assert!(validate(&cfg(TargetMode::Selected, vec![1, 1])).is_err());
    }

    #[test]
    fn all_rejects_ids() {
        assert!(validate(&cfg(TargetMode::All, vec![1])).is_err());
    }

    #[test]
    fn profile_without_jennifer_serializes_without_key() {
        let p: Profile = serde_json::from_value(base_profile()).unwrap();
        assert!(p.jennifer.is_none());
        let v = serde_json::to_value(&p).unwrap();
        assert!(!v.as_object().unwrap().contains_key("jennifer"));
    }

    #[test]
    fn profile_roundtrips_jennifer() {
        let mut v = base_profile();
        v["jennifer"] = serde_json::json!({"targets":[{"connection_id":1,"mode":"selected","domain_ids":[10000]}]});
        let p: Profile = serde_json::from_value(v.clone()).unwrap();
        assert_eq!(p.jennifer, Some(cfg(TargetMode::Selected, vec![10000])));
        let out = serde_json::to_value(&p).unwrap();
        assert_eq!(out["jennifer"], v["jennifer"]);
    }

    #[test]
    fn all_mode_serializes_without_domain_ids() {
        let mut v = base_profile();
        v["jennifer"] = serde_json::json!({"targets":[{"connection_id":1,"mode":"all"}]});
        let p: Profile = serde_json::from_value(v).unwrap();
        let out = serde_json::to_value(&p).unwrap();
        let t = &out["jennifer"]["targets"][0];
        assert_eq!(t["mode"], "all");
        assert!(!t.as_object().unwrap().contains_key("domain_ids"));
    }
}
