import { useAppSettingStore } from '../store/app-setting'
import {
	buildDiscoveryConfigArg,
	type DiscoveryConfigArg,
} from './discovery-config'

export type { DiscoveryConfigArg, DiscoveryMode } from './discovery-config'
export { DEFAULT_NOSTR_RELAYS } from './discovery-config'

export type VerifyDiscoveryResponse = {
	url: string | null
	latencyMs: number
	/** Per-relay results for `mode === 'nostr'`; absent for pkarr modes. */
	relays?: {
		url: string
		ok: boolean
		latencyMs: number
		error: string | null
	}[]
}

export function getDiscoveryConfigArg(): DiscoveryConfigArg {
	const { discoveryMode, pkarrRelayUrl, dnsOrigin, nostrRelays } =
		useAppSettingStore.getState()

	return buildDiscoveryConfigArg({
		discoveryMode,
		pkarrRelayUrl,
		dnsOrigin,
		nostrRelays,
	})
}
