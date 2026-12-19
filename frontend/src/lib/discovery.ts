import { useAppSettingStore } from '../store/app-setting'
import {
	buildDiscoveryConfigArg,
	type DiscoveryConfigArg,
} from './discovery-config'

export type { DiscoveryConfigArg, DiscoveryMode } from './discovery-config'
export { DEFAULT_NOSTR_RELAYS } from './discovery-config'

/** Fixed failure codes emitted by the relay probe. */
export type RelayProbeFailure =
	| 'timedOut'
	| 'connectFailed'
	| 'publishRejected'
	| 'publishFailed'
	| 'queryClosed'
	| 'queryFailed'
	| 'notFound'
	| 'invalidRecord'
	| 'internalError'

export type RelayProbeResult = {
	ok: boolean
	latencyMs: number
	error: RelayProbeFailure | null
}

export type VerifyDiscoveryResponse = {
	latencyMs: number
	/** Per-relay results for `mode === 'nostr'`, in submitted relay order. */
	relays?: RelayProbeResult[]
}

const RELAY_PROBE_FAILURE_MESSAGE_KEYS: Record<RelayProbeFailure, string> = {
	timedOut: 'settings.network.discovery.nostrProbeTimedOut',
	connectFailed: 'settings.network.discovery.nostrProbeConnectFailed',
	publishRejected: 'settings.network.discovery.nostrProbePublishRejected',
	publishFailed: 'settings.network.discovery.nostrProbePublishFailed',
	queryClosed: 'settings.network.discovery.nostrProbeQueryClosed',
	queryFailed: 'settings.network.discovery.nostrProbeQueryFailed',
	notFound: 'settings.network.discovery.nostrProbeNotFound',
	invalidRecord: 'settings.network.discovery.nostrProbeInvalidRecord',
	internalError: 'settings.network.discovery.nostrProbeInternalError',
}

/** Localized, URL-free message key for a fixed probe failure code. */
export function relayProbeFailureMessageKey(
	failure: RelayProbeFailure | null | undefined
): string {
	if (failure && failure in RELAY_PROBE_FAILURE_MESSAGE_KEYS) {
		return RELAY_PROBE_FAILURE_MESSAGE_KEYS[failure]
	}
	return RELAY_PROBE_FAILURE_MESSAGE_KEYS.internalError
}

export function getDiscoveryConfigArg(): DiscoveryConfigArg {
	const { discoveryMode, pkarrRelayUrl, dnsOrigin, nostrRelays } =
		useAppSettingStore.getState().committedNetworkSettings

	return buildDiscoveryConfigArg({
		discoveryMode,
		pkarrRelayUrl,
		dnsOrigin,
		nostrRelays,
	})
}
