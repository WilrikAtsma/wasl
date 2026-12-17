//! Per-app settings: applied while a matching app is focused, undone when it loses focus.

use logilinux_hidpp::devices::ScannedDevice;
use logilinux_hidpp::profiles::{DeviceProfile, ProfileSettings};
use logilinux_hidpp::{HidppClient, HidppError, HidrawTransport};

/// The settings an app rule can change.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RuleSettings {
    pub dpi: Option<u16>,
    pub fn_inverted: Option<bool>,
}

impl From<&ProfileSettings> for RuleSettings {
    fn from(s: &ProfileSettings) -> Self {
        Self {
            dpi: s.dpi,
            fn_inverted: s.fn_inverted,
        }
    }
}

#[derive(Debug, Clone)]
pub struct ActiveRule {
    pub applied: RuleSettings,
    /// What the device was set to before any rule changed it.
    before: RuleSettings,
    /// The device reconnected and may have forgotten `applied`, so write it again.
    pub rewrite: bool,
}

pub fn find(profile: &DeviceProfile, app: Option<&str>) -> Option<RuleSettings> {
    let app = app?.to_lowercase();
    profile
        .app_rules
        .iter()
        .find(|rule| app.contains(&rule.app_match.to_lowercase()))
        .map(|rule| (&rule.settings).into())
}

/// What to write for one setting when going from the `applied` rule value to the `wanted` one.
fn next_value<T: Copy + PartialEq>(
    wanted: Option<T>,
    applied: Option<T>,
    default: Option<T>,
    before: Option<T>,
    rewrite: bool,
) -> Option<T> {
    match (wanted, applied) {
        (Some(w), Some(a)) if w == a && !rewrite => None,
        (Some(w), _) => Some(w),
        (None, Some(_)) => default.or(before),
        (None, None) => None,
    }
}

/// Move a device from its previous rule (if any) to the wanted one (if any).
pub fn switch(
    device: &ScannedDevice,
    defaults: &ProfileSettings,
    previous: Option<ActiveRule>,
    wanted: Option<RuleSettings>,
) -> Result<Option<ActiveRule>, HidppError> {
    let transport = HidrawTransport::open(device.endpoint.clone())?;
    let client = HidppClient::new(&transport);
    let idx = device.key.device_idx;
    let features = &device.meta.features;

    let before = match &previous {
        Some(rule) => rule.before,
        None => RuleSettings {
            dpi: if_supported(client.get_dpi(idx, features))?.map(|d| d.current),
            fn_inverted: if_supported(client.get_fn_inversion(idx, features))?,
        },
    };
    let rewrite = previous.as_ref().is_some_and(|rule| rule.rewrite);
    let applied = previous.map(|rule| rule.applied).unwrap_or_default();
    let target = wanted.unwrap_or_default();

    let dpi = next_value(target.dpi, applied.dpi, defaults.dpi, before.dpi, rewrite);
    let fn_inverted = next_value(
        target.fn_inverted,
        applied.fn_inverted,
        defaults.fn_inverted,
        before.fn_inverted,
        rewrite,
    );
    if let Some(dpi) = dpi {
        if_supported(client.set_dpi(idx, features, dpi).map(Some))?;
    }
    if let Some(inverted) = fn_inverted {
        if_supported(client.set_fn_inversion(idx, features, inverted).map(Some))?;
    }
    Ok(wanted.map(|applied| ActiveRule {
        applied,
        before,
        rewrite: false,
    }))
}

/// Retrying only helps when the device was asleep, not when it refuses the request.
fn if_supported<T>(result: Result<Option<T>, HidppError>) -> Result<Option<T>, HidppError> {
    match result {
        Err(e) if !e.is_transient() => {
            eprintln!("app rule setting skipped: {e}");
            Ok(None)
        }
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use logilinux_hidpp::profiles::AppProfileRule;

    #[test]
    fn leaving_an_app_goes_back_to_the_default_or_the_old_value() {
        let next = |wanted, applied, default| {
            next_value::<u16>(wanted, applied, default, Some(1000), false)
        };
        assert_eq!(next(Some(800), None, Some(1600)), Some(800), "enter");
        assert_eq!(next(Some(800), Some(800), Some(1600)), None, "stay");
        assert_eq!(next(None, Some(800), Some(1600)), Some(1600), "leave, saved default");
        assert_eq!(next(None, Some(800), None), Some(1000), "leave, no saved default");
        assert_eq!(next(None, None, Some(1600)), None, "never touched");
    }

    #[test]
    fn reconnecting_inside_an_app_writes_the_rule_again() {
        assert_eq!(next_value(Some(800), Some(800), None, Some(1000), true), Some(800));
        assert_eq!(next_value(None, Some(800), None, Some(1000), true), Some(1000));
    }

    #[test]
    fn matches_part_of_the_app_name_in_any_case() {
        let mut profile = DeviceProfile::blank("MX Master 3");
        profile.app_rules.push(AppProfileRule {
            app_match: "Firefox".into(),
            settings: ProfileSettings {
                dpi: Some(800),
                ..Default::default()
            },
        });
        assert_eq!(find(&profile, Some("firefox_firefox")).unwrap().dpi, Some(800));
        assert_eq!(find(&profile, Some("code")), None);
        assert_eq!(find(&profile, None), None);
    }
}
