type NetworkSyncInput = {
	inSettings: boolean
	relayWarning: boolean
	discoveryWarning: boolean
}

/**
 * The network settings the guard can push to the device node.
 *
 * Mirrors what `buildRelayConfigArg` and `buildDiscoveryConfigArg` read, so a
 * snapshot can be both compared and sent without re-reading the store.
 */
export type NetworkSettingsSnapshot = {
	relayMode: 'default' | 'custom' | 'disabled'
	relayUrls: string[]
	relayAuthToken: string
	relayFallback: 'strict' | 'public'
	discoveryMode: 'default' | 'custom' | 'nostr'
	pkarrRelayUrl: string
	dnsOrigin: string
	nostrRelays: string[]
}

function sameStringList(a: string[], b: string[]): boolean {
	if (a.length !== b.length) return false
	return a.every((value, index) => value === b[index])
}

/** Whether two snapshots describe the same node configuration. */
export function sameNetworkSettings(
	a: NetworkSettingsSnapshot,
	b: NetworkSettingsSnapshot
): boolean {
	return (
		a.relayMode === b.relayMode &&
		sameStringList(a.relayUrls, b.relayUrls) &&
		a.relayAuthToken === b.relayAuthToken &&
		a.relayFallback === b.relayFallback &&
		a.discoveryMode === b.discoveryMode &&
		a.pkarrRelayUrl.trim() === b.pkarrRelayUrl.trim() &&
		a.dnsOrigin.trim() === b.dnsOrigin.trim() &&
		sameStringList(a.nostrRelays, b.nostrRelays)
	)
}

/**
 * Whether the node still needs to be told about the current settings.
 *
 * Compared against the last configuration that reached the node, not the
 * settings seen when Settings opened: the debounce can apply an intermediate
 * value, and restoring the entry value afterwards must still be pushed or the
 * node keeps the intermediate one.
 */
export function hasUnappliedNetworkChanges(
	current: NetworkSettingsSnapshot,
	applied: NetworkSettingsSnapshot | null
): boolean {
	if (applied === null) return false
	return !sameNetworkSettings(current, applied)
}

/**
 * The accepted baseline to keep when Settings opens.
 *
 * The first visit takes the live settings as what the node is running. A later
 * visit must not: a sync started before the visit can still be in flight, and
 * the settings the user sees may already be a correction still owed to the
 * node. Overwriting with them would make that correction look applied and
 * cancel it.
 */
export function seedAppliedSnapshot(
	applied: NetworkSettingsSnapshot | null,
	current: NetworkSettingsSnapshot
): NetworkSettingsSnapshot {
	return applied ?? current
}

/**
 * Whether an exit flush still has to call `sync`.
 *
 * The dialog's "continue" syncs by itself and marks the leave as synced, so
 * the flush that runs while leaving must not repeat it. The mark only applies
 * to a flush, though: a branch that returns without a cleanup (nothing to
 * sync, or the sync held back for the dialog) runs no flush, so leaving it set
 * would suppress the first flush of the next visit.
 */
export function shouldFlushOnLeave({
	leavingSettings,
	didSyncOnLeave,
}: {
	leavingSettings: boolean
	didSyncOnLeave: boolean
}): boolean {
	return leavingSettings && !didSyncOnLeave
}

/**
 * Whether the debounced sync may push network settings to the device node.
 *
 * A pending warning means the dialog owns the decision: it applies the full
 * configuration when the user confirms. An unconfirmed switch to custom
 * discovery must not reach the node early, because the custom mode needs its
 * pkarr URL — the backend rejects the request outright when it is missing —
 * and publishing under an unconfirmed mode is exactly what the dialog asks
 * about. Confirmed custom edits (custom-to-custom URL or DNS changes, and relay
 * edits while custom) show no dialog and are applied here.
 */
export function canSyncNetworkSettings({
	inSettings,
	relayWarning,
	discoveryWarning,
}: NetworkSyncInput): boolean {
	if (discoveryWarning) return false
	if (!inSettings && relayWarning) return false
	return true
}
