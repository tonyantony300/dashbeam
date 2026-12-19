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
	discoveryMode: 'default' | 'custom' | 'nostr' | 'disabled'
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
 * Pushes snapshots to the node one at a time, keeping what the node accepted.
 *
 * A request number cannot tell which configuration the node ended up running:
 * a rejected edit increments it too, so recording only the newest request's
 * completion throws away an earlier configuration the node accepted. Requests
 * are serialized instead, and every accepted configuration is recorded. An
 * edit made while one is in flight replaces any earlier waiting edit, and is
 * dropped if the user has moved on again by the time it is its turn.
 */
export type SerialSyncQueue = {
	request: (snapshot: NetworkSettingsSnapshot) => void
}

export function createSerialSyncQueue({
	send,
	onAccepted,
	onRejected,
	isCurrent,
}: {
	send: (snapshot: NetworkSettingsSnapshot) => Promise<boolean>
	onAccepted: (snapshot: NetworkSettingsSnapshot) => void
	/** Called when the node refuses a snapshot or a waiting one is dropped. */
	onRejected?: (snapshot: NetworkSettingsSnapshot) => void
	/** Whether a waiting snapshot is still what the user wants. */
	isCurrent: (snapshot: NetworkSettingsSnapshot) => boolean
}): SerialSyncQueue {
	// What the node is being told right now, if anything.
	let running: NetworkSettingsSnapshot | null = null
	// The edit that replaced the waiting one, if any.
	let waiting: NetworkSettingsSnapshot | null = null

	const run = (first: NetworkSettingsSnapshot) => {
		running = first
		const step = async (snapshot: NetworkSettingsSnapshot): Promise<void> => {
			const accepted = await send(snapshot)
			if (accepted) onAccepted(snapshot)
			else onRejected?.(snapshot)
			const next = waiting
			waiting = null
			// Cleared before the drop check so a request arriving during it
			// starts a fresh run instead of being lost.
			running = null
			if (next === null) return
			// The user may have moved on while the last request was in flight;
			// sending this now would apply a value they abandoned.
			if (!isCurrent(next)) {
				onRejected?.(next)
				return
			}
			run(next)
		}
		void step(first)
	}

	return {
		request(snapshot) {
			// Already on its way: a second copy would only rebuild the network.
			if (running !== null && sameNetworkSettings(running, snapshot)) return
			if (running !== null) {
				if (waiting !== null && !sameNetworkSettings(waiting, snapshot)) {
					onRejected?.(waiting)
				}
				waiting = snapshot
				return
			}
			run(snapshot)
		},
	}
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
