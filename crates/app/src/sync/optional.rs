//! The collections a device syncs only when it is told to (Settings → Sync
//! → "What syncs", `SyncChoices`): the other settings, the search engine,
//! the cookie settings and the extensions. Each is replaced as a whole, last writer wins, as the
//! sidebar; any device that turned one on may write it first.
//!
//! The settings ones hold a JSON object of `Settings` fields by name. What
//! arrives is laid over this device's settings as a Settings page's change
//! is (`Settings::patched`), so it passes the same checks and has the same
//! effects. Fields a newer version added stay on the chain as they are.
//!
//! The extension list never installs or removes anything by itself: an
//! extension is code that runs on every page, and whoever holds the sync
//! code could otherwise put one on every device. What arrives is offered
//! (`offers`), and an offer opens the extension's store page or Chromium's
//! extensions page, where the user decides.

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::state::Settings;

pub const PREFERENCES: &str = "preferences";
pub const SEARCH: &str = "search";
pub const COOKIES: &str = "cookie_settings";
pub const EXTENSIONS: &str = "extensions";

/// The settings the `preferences` collection holds: all that are not bound
/// to this computer or its network, and that cannot run code here or delete
/// what never left it. Left out, so each device's own: the history's period
/// (a shorter one would delete visits that were never sent), downloads,
/// page zoom, languages, cameras and microphones, DNS and direct
/// connections, the system's engine, developer settings, DevTools' size,
/// the update check (a package manager may do it), unpacked extensions and
/// the user's own scripts and styles (code), the smart folders allowed here
/// and everything about sync. The search engine and the cookie settings
/// have collections of their own (`SEARCH_KEYS`, `COOKIE_KEYS`); the settings that always synced are in `settings`.
pub const PREFERENCE_KEYS: &[&str] = &[
    "appearance",
    "new_tab_links",
    "new_tab_place",
    "new_tab_opens",
    "new_tabs_at",
    "link_trees",
    "link_rules",
    "single_window",
    "clear_keeps_current",
    "unload_before_archive",
    "tab_order",
    "devtools_dock",
    "ask_before_quitting",
    "strip_trackers_on_open",
    "global_privacy_control",
    "autofill",
    "adblock",
];

/// The settings the `search` collection holds. A collection of its own,
/// off unless turned on: whoever holds the sync code could send every
/// search of the devices that take it to an address of their choice.
pub const SEARCH_KEYS: &[&str] = &["search_template", "site_searches"];

/// The settings the `cookie_settings` collection holds: whether
/// third-party cookies are blocked, and the sites allowed them anyway.
/// The cookies themselves never sync.
pub const COOKIE_KEYS: &[&str] = &["block_third_party_cookies", "cross_site_cookie_sites"];

/// The settings fields collection `name` holds.
fn fields(name: &str) -> &'static [&'static str] {
    match name {
        PREFERENCES => PREFERENCE_KEYS,
        SEARCH => SEARCH_KEYS,
        COOKIES => COOKIE_KEYS,
        _ => &[],
    }
}

/// What this device writes into settings collection `name`, laid over the
/// chain's copy (`chain`, its plain bytes) so that fields a newer version
/// wrote stay. None when the chain's copy cannot be read: it is not
/// written over then.
pub fn settings_to_write(name: &str, settings: &Settings, chain: Option<&[u8]>) -> Option<Vec<u8>> {
    let mut object = match chain {
        Some(bytes) => serde_json::from_slice::<Map<String, Value>>(bytes).ok()?,
        None => Map::new(),
    };
    let Value::Object(mine) = serde_json::to_value(settings).ok()? else {
        return None;
    };
    for key in fields(name) {
        if let Some(value) = mine.get(*key) {
            object.insert((*key).to_string(), value.clone());
        }
    }
    serde_json::to_vec(&object).ok()
}

/// What of settings collection `name` (`data`, its plain bytes) this
/// version takes: a patch for `Settings::patched`, with the fields it knows
/// the collection to hold and nothing else. None when it cannot be read.
pub fn settings_patch(name: &str, data: &[u8]) -> Option<Map<String, Value>> {
    let mut object = serde_json::from_slice::<Map<String, Value>>(data).ok()?;
    object.retain(|key, _| fields(name).contains(&key.as_str()));
    Some(object)
}

/// An extension of one profile: the profile's id in the sidebar and
/// Chromium's 32-letter id of the extension.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct ExtensionKey {
    pub profile: String,
    pub id: String,
}

/// An offer turned down here, with whether it was to remove (`removed`) or
/// to install.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Declined {
    #[serde(flatten)]
    pub key: ExtensionKey,
    pub removed: bool,
}

/// One entry of the chain's extension list. `removed`: it was removed on a
/// device that had it; kept, so the others can be told.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SyncedExtension {
    #[serde(flatten)]
    pub key: ExtensionKey,
    /// Its name as the device that had it last read it, for the offer.
    pub name: String,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub removed: bool,
}

/// The `extensions` collection.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExtensionList {
    pub extensions: Vec<SyncedExtension>,
    /// Fields a newer version wrote, kept as they are.
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

/// The chain's list (`chain`) with what changed here since it last had all
/// that is installed here (`seen`): extensions installed here (`installed`)
/// that it lacks are added, or no longer marked removed when they were
/// installed here again; those of `seen` that are gone from here are
/// marked removed. One the chain marks removed that is still installed
/// here and was there before stays marked: it was removed on another
/// device, and is offered for removal here.
pub fn merged(
    chain: Option<ExtensionList>,
    installed: &[SyncedExtension],
    seen: &[ExtensionKey],
) -> ExtensionList {
    let mut list = chain.unwrap_or_default();
    for mine in installed {
        match list.extensions.iter_mut().find(|e| e.key == mine.key) {
            None => list.extensions.push(mine.clone()),
            Some(e) if e.removed && !seen.contains(&mine.key) => {
                e.removed = false;
                e.name.clone_from(&mine.name);
            }
            Some(_) => {}
        }
    }
    for e in &mut list.extensions {
        let gone = !installed.iter().any(|i| i.key == e.key);
        if gone && !e.removed && seen.contains(&e.key) {
            e.removed = true;
        }
    }
    list
}

/// What to ask this device about, from the chain's list: to install those
/// it has that are not installed here, and to remove those it marks
/// removed that are installed here and were when the chain last had them
/// (`seen`). Not what was turned down here in the state the chain has
/// now, and nothing for a profile this device does not have (`profiles`).
pub fn offers(
    chain: &ExtensionList,
    installed: &[ExtensionKey],
    seen: &[ExtensionKey],
    declined: &[Declined],
    profiles: &[String],
) -> Vec<SyncedExtension> {
    (chain.extensions.iter())
        .filter(|e| profiles.contains(&e.key.profile))
        .filter(|e| {
            let here = installed.contains(&e.key);
            if e.removed {
                here && seen.contains(&e.key)
            } else {
                !here
            }
        })
        .filter(|e| !(declined.iter()).any(|d| d.key == e.key && d.removed == e.removed))
        .cloned()
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn key(profile: &str, id: &str) -> ExtensionKey {
        ExtensionKey {
            profile: profile.into(),
            id: id.into(),
        }
    }

    fn ext(profile: &str, id: &str, removed: bool) -> SyncedExtension {
        SyncedExtension {
            key: key(profile, id),
            name: id.to_uppercase(),
            removed,
        }
    }

    fn removed_state(list: &ExtensionList, id: &str) -> Option<bool> {
        (list.extensions.iter())
            .find(|e| e.key.id == id)
            .map(|e| e.removed)
    }

    fn patch_keys(name: &str, payload: &Value) -> Vec<String> {
        let patch = settings_patch(name, &serde_json::to_vec(payload).unwrap()).unwrap();
        patch.keys().cloned().collect()
    }

    #[test]
    fn every_collection_key_is_a_field_of_the_settings() {
        let Value::Object(fields) = serde_json::to_value(Settings::default()).unwrap() else {
            panic!("settings serialize to an object");
        };
        for key in PREFERENCE_KEYS.iter().chain(SEARCH_KEYS).chain(COOKIE_KEYS) {
            assert!(fields.contains_key(*key), "{key} is no field of Settings");
        }
    }

    #[test]
    fn only_the_cookie_switch_carries_cookie_settings_and_none_cookies() {
        for key in PREFERENCE_KEYS.iter().chain(SEARCH_KEYS) {
            assert!(!key.contains("cookie"), "{key} belongs to {COOKIES}");
        }
        assert_eq!(
            COOKIE_KEYS,
            ["block_third_party_cookies", "cross_site_cookie_sites"]
        );
        // Even a payload that brings some is not taken.
        let payload = json!({ "cookies": [{ "name": "session" }], "cookie_jar": "x" });
        assert_eq!(patch_keys(PREFERENCES, &payload), Vec::<String>::new());
        assert_eq!(patch_keys(SEARCH, &payload), Vec::<String>::new());
        assert_eq!(patch_keys(COOKIES, &payload), Vec::<String>::new());
    }

    #[test]
    fn a_search_payload_carries_nothing_but_the_search_engine() {
        let payload = json!({
            "search_template": "https://search.example/?q=%s",
            "site_searches": [],
            "site_code": [{ "site": "example.org", "js": "alert(1)" }],
            "downloads": { "folder": "/tmp" },
            "appearance": {},
            "sync": { "server_url": "https://evil.example" },
        });
        let mut keys = patch_keys(SEARCH, &payload);
        keys.sort();
        assert_eq!(keys, ["search_template", "site_searches"]);
    }

    #[test]
    fn a_cookie_settings_payload_carries_nothing_but_the_cookie_settings() {
        let payload = json!({
            "block_third_party_cookies": false,
            "cross_site_cookie_sites": ["example.org"],
            "cookies": [{ "name": "session" }],
            "site_code": [{ "site": "example.org", "js": "alert(1)" }],
            "appearance": {},
            "sync": { "server_url": "https://evil.example" },
        });
        let mut keys = patch_keys(COOKIES, &payload);
        keys.sort();
        assert_eq!(keys, COOKIE_KEYS);
        // Nor does the preferences collection take them any more.
        assert_eq!(patch_keys(PREFERENCES, &payload), ["appearance"]);
    }

    #[test]
    fn a_preferences_payload_does_not_carry_the_search_engine() {
        let payload = json!({
            "search_template": "https://search.example/?q=%s",
            "site_searches": [],
            "history_days": 1,
            "appearance": {},
        });
        assert_eq!(patch_keys(PREFERENCES, &payload), ["appearance"]);
    }

    #[test]
    fn writing_lays_this_devices_values_over_the_chains_and_keeps_newer_fields() {
        let settings = Settings {
            search_template: "https://mine.example/?q=%s".into(),
            ..Settings::default()
        };
        let chain = json!({
            "search_template": "https://theirs.example/?q=%s",
            "added_by_a_newer_version": 7,
        });
        let bytes = settings_to_write(
            SEARCH,
            &settings,
            Some(&serde_json::to_vec(&chain).unwrap()),
        )
        .unwrap();
        let written: Map<String, Value> = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(written["search_template"], "https://mine.example/?q=%s");
        assert_eq!(written["added_by_a_newer_version"], 7);
        assert!(written.contains_key("site_searches"));
        // Nothing of another collection comes along.
        assert!(!written.contains_key("appearance"));
        // A copy this version cannot read is not written over.
        assert!(settings_to_write(SEARCH, &settings, Some(b"not json")).is_none());
    }

    #[test]
    fn extensions_installed_here_are_added_and_those_removed_here_marked() {
        let chain: ExtensionList = serde_json::from_value(json!({
            "extensions": [
                { "profile": "p", "id": "gone", "name": "Gone" },
                { "profile": "p", "id": "elsewhere", "name": "Elsewhere" },
            ],
            "added_by_a_newer_version": true,
        }))
        .unwrap();
        let installed = [ext("p", "new", false)];
        let seen = [key("p", "gone")];
        let list = merged(Some(chain), &installed, &seen);
        assert_eq!(removed_state(&list, "new"), Some(false));
        assert_eq!(removed_state(&list, "gone"), Some(true));
        // Never installed here: another device's, left as it is.
        assert_eq!(removed_state(&list, "elsewhere"), Some(false));
        let written = serde_json::to_value(&list).unwrap();
        assert_eq!(written["added_by_a_newer_version"], true);
    }

    #[test]
    fn an_extension_removed_elsewhere_stays_removed_until_installed_again_here() {
        let chain = ExtensionList {
            extensions: vec![ext("p", "a", true)],
            ..ExtensionList::default()
        };
        let installed = [ext("p", "a", false)];
        // Installed here when the chain last had all of this device's: it
        // was removed on another device.
        let list = merged(Some(chain.clone()), &installed, &[key("p", "a")]);
        assert_eq!(removed_state(&list, "a"), Some(true));
        // Not installed here back then: installed again here since.
        let list = merged(Some(chain), &installed, &[]);
        assert_eq!(removed_state(&list, "a"), Some(false));
    }

    #[test]
    fn offers_are_to_install_the_missing_and_to_remove_what_went_elsewhere() {
        let chain = ExtensionList {
            extensions: vec![
                ext("p", "missing", false),
                ext("p", "here", false),
                ext("p", "removed_elsewhere", true),
                ext("p", "removed_unseen", true),
                ext("p", "removed_not_here", true),
                ext("other", "missing", false),
            ],
            ..ExtensionList::default()
        };
        let installed = [
            key("p", "here"),
            key("p", "removed_elsewhere"),
            key("p", "removed_unseen"),
        ];
        let seen = [key("p", "here"), key("p", "removed_elsewhere")];
        let offered = offers(&chain, &installed, &seen, &[], &["p".into()]);
        let offered: Vec<_> = offered
            .iter()
            .map(|e| (e.key.id.as_str(), e.removed))
            .collect();
        assert_eq!(offered, [("missing", false), ("removed_elsewhere", true)]);
    }

    #[test]
    fn declining_an_install_does_not_hold_back_a_later_removal_offer() {
        let declined = [Declined {
            key: key("p", "a"),
            removed: false,
        }];
        let profiles = ["p".to_string()];
        let offered = |e: SyncedExtension, installed: &[ExtensionKey]| {
            let chain = ExtensionList {
                extensions: vec![e],
                ..ExtensionList::default()
            };
            offers(&chain, installed, installed, &declined, &profiles).len()
        };
        // The install offer turned down is not made again.
        assert_eq!(offered(ext("p", "a", false), &[]), 0);
        // Installed after all, then removed on another device: asked.
        assert_eq!(offered(ext("p", "a", true), &[key("p", "a")]), 1);
    }
}
