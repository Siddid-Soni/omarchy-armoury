use armoury_proto::ModeSettings;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Limit { Pl1, Pl2, Pl3, NvBoost, NvTemp }

impl Limit {
    pub const ALL: [Limit; 5] = [Limit::Pl1, Limit::Pl2, Limit::Pl3, Limit::NvBoost, Limit::NvTemp];
    pub fn attr(self) -> &'static str {
        match self { Self::Pl1 => "ppt_pl1_spl", Self::Pl2 => "ppt_pl2_sppt", Self::Pl3 => "ppt_pl3_fppt", Self::NvBoost => "nv_dynamic_boost", Self::NvTemp => "nv_temp_target" }
    }
    /// Used when firmware reports no range (g-helper-linux defaults, non-HX Intel).
    pub fn fallback(self) -> (i32, i32) {
        match self { Self::Pl1 | Self::Pl2 | Self::Pl3 => (5, 150), Self::NvBoost => (5, 25), Self::NvTemp => (75, 87) }
    }
    pub fn label(self) -> &'static str {
        match self { Self::Pl1 => "PL1", Self::Pl2 => "PL2", Self::Pl3 => "PL3 (fPPT)", Self::NvBoost => "Dynamic Boost", Self::NvTemp => "GPU temp target" }
    }
    /// Field name in ModeSettings / JSON.
    pub fn key(self) -> &'static str {
        match self { Self::Pl1 => "pl1", Self::Pl2 => "pl2", Self::Pl3 => "pl3", Self::NvBoost => "nv_boost", Self::NvTemp => "nv_temp" }
    }
    pub fn value(self, s: &ModeSettings) -> Option<i32> {
        match self { Self::Pl1 => s.pl1, Self::Pl2 => s.pl2, Self::Pl3 => s.pl3, Self::NvBoost => s.nv_boost, Self::NvTemp => s.nv_temp }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Bounds { pub min: i32, pub max: i32 }

pub fn bounds(limit: Limit, reported: Option<(i32, i32)>) -> Bounds {
    match reported {
        Some((min, max)) if 0 < min && min <= max => Bounds { min, max },
        _ => { let (min, max) = limit.fallback(); Bounds { min, max } }
    }
}

pub fn validate(s: &ModeSettings, b: impl Fn(Limit) -> Bounds) -> Result<(), String> {
    for l in Limit::ALL {
        if let Some(v) = l.value(s) {
            let Bounds { min, max } = b(l);
            if v < min || v > max { return Err(format!("{} must be {min}–{max}", l.label())); }
        }
    }
    let range = |v: Option<i32>, lo: i32, hi: i32, what: &str| match v {
        Some(x) if x < lo || x > hi => Err(format!("{what} must be {lo}–{hi}")),
        _ => Ok(()),
    };
    range(s.uv_mv, -150, 0, "undervolt (mV)")?;
    range(s.gpu_core_offset, -500, 500, "GPU core offset (MHz)")?;
    range(s.gpu_mem_offset, -2000, 3000, "GPU memory offset (MHz)")?;
    for (v, what) in [(s.gpu_core_lock, "GPU core lock"), (s.gpu_mem_lock, "GPU memory lock")] {
        if let Some(m) = v { if m != 0 && !(200..=3000).contains(&m) { return Err(format!("{what} must be 0 (off) or 200–3000 MHz")); } }
    }
    if let (Some(p1), Some(p2)) = (s.pl1, s.pl2) {
        if p1 > p2 { return Err("PL1 must not exceed PL2".into()); }
    }
    if let (Some(p2), Some(p3)) = (s.pl2, s.pl3) {
        if p2 > p3 { return Err("PL2 must not exceed PL3 (fPPT)".into()); }
    }
    if let (Some(p1), Some(p3)) = (s.pl1, s.pl3) {
        if p1 > p3 { return Err("PL1 must not exceed PL3 (fPPT)".into()); }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fb(l: Limit) -> Bounds { bounds(l, None) }

    #[test]
    fn firmware_bounds_used_only_when_sane() {
        assert_eq!(bounds(Limit::Pl1, Some((-1, -1))), Bounds { min: 5, max: 150 });
        assert_eq!(bounds(Limit::Pl1, Some((15, 90))), Bounds { min: 15, max: 90 });
        assert_eq!(bounds(Limit::NvTemp, None), Bounds { min: 75, max: 87 });
    }

    #[test]
    fn accepts_in_range() {
        let s = ModeSettings { pl1: Some(120), pl2: Some(150), nv_boost: Some(25), nv_temp: Some(87), ..Default::default() };
        assert!(validate(&s, fb).is_ok());
        assert!(validate(&ModeSettings::default(), fb).is_ok());
    }

    #[test]
    fn rejects_out_of_range_and_inverted() {
        let e = validate(&ModeSettings { pl1: Some(200), ..Default::default() }, fb).unwrap_err();
        assert!(e.contains("PL1") && e.contains("5–150"), "{e}");
        let e = validate(&ModeSettings { pl1: Some(140), pl2: Some(100), ..Default::default() }, fb).unwrap_err();
        assert!(e.contains("PL1") && e.contains("PL2"), "{e}");
        assert!(validate(&ModeSettings { nv_temp: Some(90), ..Default::default() }, fb).is_err());
    }

    #[test]
    fn tuning_ranges() {
        assert!(validate(&ModeSettings { uv_mv: Some(-200), ..Default::default() }, fb).unwrap_err().contains("undervolt"));
        assert!(validate(&ModeSettings { gpu_core_offset: Some(900), ..Default::default() }, fb).is_err());
        assert!(validate(&ModeSettings { gpu_mem_lock: Some(50), ..Default::default() }, fb).is_err());
        assert!(validate(&ModeSettings { uv_mv: Some(-40), gpu_core_offset: Some(100), gpu_core_lock: Some(0), ..Default::default() }, fb).is_ok());
    }

    #[test]
    fn pl1_above_pl2_rejected() {
        let s = ModeSettings { pl1: Some(90), pl2: Some(80), ..Default::default() };
        assert!(validate(&s, |_| Bounds { min: 5, max: 150 }).unwrap_err().contains("PL1"));
    }

    #[test]
    fn pl3_validation() {
        let ok = ModeSettings { pl1: Some(25), pl2: Some(30), pl3: Some(35), ..Default::default() };
        assert!(validate(&ok, fb).is_ok());

        let bad_range = ModeSettings { pl3: Some(200), ..Default::default() };
        assert!(validate(&bad_range, fb).unwrap_err().contains("PL3 (fPPT)"));

        let bad_p2 = ModeSettings { pl2: Some(50), pl3: Some(35), ..Default::default() };
        assert!(validate(&bad_p2, fb).unwrap_err().contains("PL2 must not exceed PL3"));

        let bad_p1 = ModeSettings { pl1: Some(40), pl3: Some(35), ..Default::default() };
        assert!(validate(&bad_p1, fb).unwrap_err().contains("PL1 must not exceed PL3"));
    }
}
