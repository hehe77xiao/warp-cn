use thousands::Separable;
use warp_graphql::billing::AddonCreditsOption;
use warp_i18n::t;


/// What an add-on pack buys.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PackAmount(i32);

impl PackAmount {
    pub fn of(option: &AddonCreditsOption) -> Self {
        Self(option.credits)
    }

    /// The bare figure, as shown on a pack button: `1,000`.
    pub fn short_label(self) -> String {
        self.0.separate_with_commas()
    }

    /// The figure with its unit, for prose: `1,000 credits`.
    pub fn label(self) -> String {
        if self.0 == 1 {
            "1 credit".to_string()
        } else {
            format!("{} credits", self.0.separate_with_commas())
        }
    }
}

/// Formats a price in US cents as `$10` when it is a whole number of dollars and as `$10.50`
/// otherwise.
pub fn format_price(cents: i32) -> String {
    if cents % 100 == 0 {
        format!("${}", cents / 100)
    } else {
        format!("${:.2}", f64::from(cents) / 100.)
    }
}

/// A pack's menu label: its price after any plan premium, then what it buys, e.g.
/// `$10 / 1,000 credits` or `$11 / $10 of usage`.
pub fn pack_menu_label(option: &AddonCreditsOption, premium_bps: i32) -> String {
    format!(
        "{} / {}",
        format_price(option.price_usd_cents_with_premium(premium_bps)),
        PackAmount::of(option).label()
    )
}

/// Whether some pack is cheaper per credit than the catalog's first (smallest) one, by the
/// whole-percent measure the pack menus badge.
pub fn larger_packs_cost_less_per_credit(options: &[AddonCreditsOption]) -> bool {
    let Some(base_rate) = options.first().map(AddonCreditsOption::rate) else {
        return false;
    };
    options
        .iter()
        .any(|option| option.discount_percent(base_rate) > 0)
}

/// The add-on credits panel's description. It promises a better per-credit rate on larger packs
/// only when `options` actually offers one, so it stays true for flat-rate catalogs such as
/// usage packs shown in credits.
pub fn addon_credits_description(options: &[AddonCreditsOption]) -> String {
    if larger_packs_cost_less_per_credit(options) {
        t!("settings-billing-addon-description")
    } else {
        t!("settings-billing-addon-description-no-volume-discount")
    }
}

#[cfg(test)]
#[path = "addon_pack_tests.rs"]
mod tests;
