import { DEFAULT_NOSTR_RELAYS, type DiscoveryMode } from './discovery-config.js'
import type { RelayFallback, RelayMode } from './relay-config.js'

/**
 * The relay + discovery configuration the device node runs with.
 *
 * Kept separate from the editor draft in the settings store: only a snapshot
 * the node accepted is committed, and only the committed snapshot is mirrored
 * into the legacy flat fields older builds read.
 */
export type NetworkSettings = {
	relayMode: RelayMode
	relayUrls: string[]
	relayAuthToken: string
	relayFallback: RelayFallback
	discoveryMode: DiscoveryMode
	pkarrRelayUrl: string
	dnsOrigin: string
	nostrRelays: string[]
}

export const DEFAULT_NETWORK_SETTINGS: NetworkSettings = {
	relayMode: 'default',
	relayUrls: [''],
	relayAuthToken: '',
	relayFallback: 'strict',
	discoveryMode: 'default',
	pkarrRelayUrl: '',
	dnsOrigin: '',
	nostrRelays: [...DEFAULT_NOSTR_RELAYS],
}

function isRecord(value: unknown): value is Record<string, unknown> {
	return typeof value === 'object' && value !== null && !Array.isArray(value)
}

function cloneNetworkSettings(settings: NetworkSettings): NetworkSettings {
	return {
		relayMode: settings.relayMode,
		relayUrls: [...settings.relayUrls],
		relayAuthToken: settings.relayAuthToken,
		relayFallback: settings.relayFallback,
		discoveryMode: settings.discoveryMode,
		pkarrRelayUrl: settings.pkarrRelayUrl,
		dnsOrigin: settings.dnsOrigin,
		nostrRelays: [...settings.nostrRelays],
	}
}

function parseRelayMode(value: unknown): RelayMode {
	return value === 'custom' || value === 'disabled' ? value : 'default'
}

function parseRelayFallback(value: unknown): RelayFallback {
	return value === 'public' ? 'public' : 'strict'
}

function parseDiscoveryMode(
	value: unknown,
	fallback: DiscoveryMode
): DiscoveryMode {
	if (value === undefined) return fallback
	return value === 'default' || value === 'custom' || value === 'nostr'
		? value
		: 'disabled'
}

function parseStringList(value: unknown, fallback: string[]): string[] {
	if (!Array.isArray(value)) return [...fallback]
	if (!value.every((item): item is string => typeof item === 'string')) {
		return [...fallback]
	}
	return [...value]
}

/**
 * Normalize an explicit Nostr relay list for migration.
 *
 * Omitted legacy fields select the public defaults; any explicit value that is
 * not an array of strings (including `null`, objects, or mixed arrays) is an
 * unusable saved list and becomes empty so startup fails closed.
 */
function parseNostrRelayList(value: unknown): string[] {
	if (value === undefined) return [...DEFAULT_NOSTR_RELAYS]
	if (!Array.isArray(value)) return []
	if (!value.every((item): item is string => typeof item === 'string')) {
		return []
	}
	return [...value]
}

function parseNetworkSettings(
	value: unknown,
	fallback: NetworkSettings
): NetworkSettings {
	if (!isRecord(value)) return cloneNetworkSettings(fallback)

	return {
		relayMode:
			value.relayMode === undefined
				? fallback.relayMode
				: parseRelayMode(value.relayMode),
		relayUrls:
			value.relayUrls === undefined
				? [...fallback.relayUrls]
				: parseStringList(value.relayUrls, ['']),
		relayAuthToken:
			typeof value.relayAuthToken === 'string'
				? value.relayAuthToken
				: fallback.relayAuthToken,
		relayFallback:
			value.relayFallback === undefined
				? fallback.relayFallback
				: parseRelayFallback(value.relayFallback),
		discoveryMode:
			value.discoveryMode === undefined
				? fallback.discoveryMode
				: parseDiscoveryMode(value.discoveryMode, fallback.discoveryMode),
		pkarrRelayUrl:
			typeof value.pkarrRelayUrl === 'string'
				? value.pkarrRelayUrl
				: fallback.pkarrRelayUrl,
		dnsOrigin:
			typeof value.dnsOrigin === 'string'
				? value.dnsOrigin
				: fallback.dnsOrigin,
		nostrRelays:
			value.nostrRelays === undefined
				? [...fallback.nostrRelays]
				: parseNostrRelayList(value.nostrRelays),
	}
}

function legacyNetworkSettings(
	state: Record<string, unknown>
): NetworkSettings {
	return {
		relayMode: parseRelayMode(state.relayMode),
		relayUrls: parseStringList(
			state.relayUrls,
			DEFAULT_NETWORK_SETTINGS.relayUrls
		),
		relayAuthToken:
			typeof state.relayAuthToken === 'string' ? state.relayAuthToken : '',
		relayFallback: parseRelayFallback(state.relayFallback),
		discoveryMode: parseDiscoveryMode(state.discoveryMode, 'default'),
		pkarrRelayUrl:
			typeof state.pkarrRelayUrl === 'string' ? state.pkarrRelayUrl : '',
		dnsOrigin: typeof state.dnsOrigin === 'string' ? state.dnsOrigin : '',
		nostrRelays: parseNostrRelayList(state.nostrRelays),
	}
}

export type MigratedNetworkSettingsState = NetworkSettings & {
	committedNetworkSettings: NetworkSettings
	networkDraft: NetworkSettings
	relayMode: RelayMode
}

/**
 * Migrate a persisted settings state (or `undefined`) into committed settings,
 * a draft, and the old-build-compatible flat mirror fields.
 *
 * - A persisted committed snapshot wins over legacy flat fields.
 * - Legacy files (before committed snapshots existed) seed both committed and
 *   draft from the flat fields.
 * - The legacy mirror is always derived from the committed snapshot, so an
 *   unconfirmed draft never leaks into a rollback-readable field. Legacy builds
 *   only understand `default`/`custom` discovery, so a committed `nostr` mode
 *   mirrors as `default`.
 */
export function migrateNetworkSettingsState(
	state: unknown
): MigratedNetworkSettingsState {
	const record = isRecord(state) ? state : {}
	const legacy = legacyNetworkSettings(record)

	const committed = isRecord(record.committedNetworkSettings)
		? parseNetworkSettings(record.committedNetworkSettings, legacy)
		: legacy
	const draft = isRecord(record.networkDraft)
		? parseNetworkSettings(record.networkDraft, committed)
		: cloneNetworkSettings(committed)

	return {
		...committedNetworkPatch(committed),
		networkDraft: draft,
	}
}

export type CommittedNetworkPatch = NetworkSettings & {
	committedNetworkSettings: NetworkSettings
}

/**
 * Fields to persist when a snapshot is committed: the snapshot itself plus the
 * flat mirror older builds and legacy Rust startup readers understand.
 */
export function committedNetworkPatch(
	committed: NetworkSettings
): CommittedNetworkPatch {
	return {
		committedNetworkSettings: cloneNetworkSettings(committed),
		relayMode: committed.relayMode,
		relayUrls: [...committed.relayUrls],
		relayAuthToken: committed.relayAuthToken,
		relayFallback: committed.relayFallback,
		discoveryMode:
			committed.discoveryMode === 'nostr' ? 'default' : committed.discoveryMode,
		pkarrRelayUrl: committed.pkarrRelayUrl,
		dnsOrigin: committed.dnsOrigin,
		nostrRelays: [...committed.nostrRelays],
	}
}
