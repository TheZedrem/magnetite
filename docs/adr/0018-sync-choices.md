# ADR-0018: Each device chooses what syncs; extensions are offered, not installed

- Status: proposed (2026-12-28). Extends ADR-0005.

## Context

Sync kept the sidebar, the archive and a fixed set of settings. The search
engine, appearance and the remaining settings were left out on purpose, and
extensions had no sync at all. People coming from Brave expect to sync
"everything" and to pick what that is per device.

Two limits shape it. Whoever holds the 24 words can write any collection,
so what a device takes must not let them harm it (`docs/design/security.md`);
the search engine was kept out for that reason. And Magnetite cannot
uninstall a Web Store extension from code: CEF's `Extensions.uninstall`
covers unpacked extensions only, and editing Chromium's preference files
behind its back breaks with each CEF update.

## Decision

- **Per-device choices** (`SyncSettings::choices`, never synced): "Tabs"
  (the existing `sidebar` and `archive` collections) and "Basic settings"
  (the existing `settings` collection), on at first; "All other settings"
  (`preferences`), "Search engine" (`search`), "Cookie settings"
  (`cookie_settings`) and "Extensions" (`extensions`), off at first.
  Existing chains change nothing. The devices list has no switch: it is
  the chain.
- **One collection per choice.** The server needs no change: collection ids
  come from names (ADR-0005). A device with a choice off neither reads nor
  writes that collection, so devices can disagree without overwriting each
  other's fields, and the per-field "carried options" of `settings` are not
  needed. Any device that turns a collection on may write it first.
- **Settings collections hold `Settings` fields by name**, from a fixed list
  per collection. What arrives is laid over the settings through
  `Settings::patched`, the Settings page's own path, so it passes the same
  checks and has the same effects; fields a newer version added stay on the
  chain. Fields bound to the computer, able to run code, or able to delete
  local data that never left it stay out (the spec lists them).
- **Cookies never sync**, under any choice. Neither do logins. The cookie
  *settings* (blocking third-party cookies, sites allowed them) have a
  switch of their own, so "All other settings" does not bring them along.
- **Extensions are offered.** The collection lists each profile's Web Store
  extensions, merged rather than replaced: a device adds what it installed
  and marks removed what it removed since the list last had all of its
  extensions (`extensions_seen`). Arrivals and removals become offers in
  Settings → Sync. Accepting one opens the Web Store page or Chromium's
  extensions page on that extension, where the user installs or removes it;
  declining one is remembered per state.

## Consequences

- Holding the words still cannot run code on a device: an extension needs
  the user's click in the Web Store, and scripts and unpacked extensions do
  not sync. With "Search engine" on, it can redirect searches; the switch
  says so.
- Removing an extension takes a click on every device. Silent removal would
  need an uninstall path that CEF does not offer.
- Extension data (`chrome.storage.sync`) does not travel.
- Phones ignore the new collections until they choose to read them.
