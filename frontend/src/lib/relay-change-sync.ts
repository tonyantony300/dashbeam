type NetworkSyncInput = {
	inSettings: boolean
	relayWarning: boolean
	discoveryWarning: boolean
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
