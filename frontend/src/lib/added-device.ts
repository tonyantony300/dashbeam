/**
 * Which paired device a pairing sheet just added. Pure: the sheet keeps `known`
 * between renders and owns the UI. Nothing is reported until the paired list has
 * hydrated, and only a single new device counts; two at once is ambiguous.
 *
 * The pairing events carry no endpoint id, so the snapshot diff is the only signal.
 */
export interface AddedDeviceStep {
	/** Endpoint ids to diff against next time; `null` until hydrated. */
	known: string[] | null
	/** The one device that appeared since `known`, or `null`. */
	added: string | null
}

export function pairedDeviceStep(
	known: string[] | null,
	hydrated: boolean,
	endpointIds: string[]
): AddedDeviceStep {
	if (!hydrated) return { known: null, added: null }
	// First hydrated look: whatever is paired already is not "just added".
	if (known == null) return { known: endpointIds, added: null }
	const fresh = endpointIds.filter((id) => !known.includes(id))
	return {
		known: endpointIds,
		added: fresh.length === 1 ? fresh[0] : null,
	}
}
