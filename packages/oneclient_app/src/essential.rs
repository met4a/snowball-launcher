use oneclient_content::packages::ProviderId;

use crate::i18n::t;

#[derive(Debug, Clone, Copy)]
pub struct EssentialPackage {
    pub provider: ProviderId,
    pub project_id: &'static str,
    pub name: &'static str,
    pub disable_body: fn() -> &'static str,
    pub remove_body: fn() -> &'static str,
}

impl PartialEq for EssentialPackage {
    fn eq(&self, other: &Self) -> bool {
        self.provider == other.provider && self.project_id == other.project_id
    }
}

impl Eq for EssentialPackage {}

pub const SNOWBALL: EssentialPackage = EssentialPackage {
    provider: ProviderId::Local,
    project_id: "snowball-client",
    name: "Snowball Client",
    disable_body: || t("oneclient.essential.snowball.disable_body"),
    remove_body: || t("oneclient.essential.snowball.remove_body"),
};

pub const ESSENTIAL_PACKAGES: &[EssentialPackage] = &[SNOWBALL];

pub fn lookup(provider: ProviderId, package_id: &str) -> Option<&'static EssentialPackage> {
    ESSENTIAL_PACKAGES
        .iter()
        .find(|package| package.provider == provider && package.project_id == package_id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_built_in_snowball_mod_is_guarded() {
        assert_eq!(
            lookup(ProviderId::Local, "snowball-client").map(|p| p.name),
            Some("Snowball Client")
        );
        assert!(lookup(ProviderId::Modrinth, "snowball-client").is_none());
        assert!(lookup(ProviderId::Modrinth, "AibBIVmj").is_none());
    }
}
