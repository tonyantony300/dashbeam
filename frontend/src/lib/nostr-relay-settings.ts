import { isValidNostrRelayUrl } from './discovery-url-validation.js'

/**
 * Canonical relay list to commit for an editor draft, or `null` when the draft
 * must stay local.
 *
 * Blank rows are editor placeholders. Only a draft with at least one non-blank
 * relay and no invalid non-blank relay may be committed: persisting `['']` or
 * an invalid entry lets Rust treat the saved list as unset (falling back to
 * public relays) or reject the whole discovery config.
 */
export function relayDraftToCommit(draft: string[]): string[] | null {
	const relays = draft.map((url) => url.trim()).filter((url) => url.length > 0)
	if (relays.length === 0) return null
	if (!relays.every((url) => isValidNostrRelayUrl(url))) return null
	return relays
}

/**
 * Normalize the persisted `nostrRelays` value during store migration.
 *
 * `undefined` means the settings file predates Nostr discovery; returning
 * `undefined` leaves it out of the migrated patch so the store's default list
 * applies. An explicit array, including an empty or all-blank one, is kept so
 * an unusable saved list fails closed instead of becoming the public defaults.
 */
export function migratePersistedNostrRelays(
	value: unknown
): string[] | undefined {
	if (value === undefined) return undefined
	if (!Array.isArray(value)) return []
	return value.filter((item): item is string => typeof item === 'string')
}
