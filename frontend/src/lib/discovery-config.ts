import { IS_WEB } from './platform.js'

export type DiscoveryMode = 'default' | 'custom' | 'nostr' | 'disabled'

export type DiscoveryConfigArg = {
	mode: DiscoveryMode
	pkarr_relay_url?: string | null
	dns_origin?: string | null
	/**
	 * Only meaningful for `mode === 'nostr'`. Omitted lets Rust use its
	 * prefilled defaults; an explicit empty list is rejected rather than
	 * selecting those public defaults.
	 */
	nostr_relays?: string[]
}

export type DiscoveryConfigInput = {
	discoveryMode: DiscoveryMode
	pkarrRelayUrl: string
	dnsOrigin?: string
	nostrRelays?: string[]
}

/**
 * Relays prefilled when the user first picks Nostr discovery.
 *
 * Mirrors `DEFAULT_RELAYS` in `engine/protocol/src/nostr/relays.rs` — Rust owns
 * the list because the device node starts before the webview and needs relays
 * when no settings exist yet. Keep the two in step; the engine side is the one
 * that actually publishes.
 */
export const DEFAULT_NOSTR_RELAYS = [
	'wss://nos.lol',
	'wss://relay.ditto.pub',
	'wss://relay.primal.net',
]

/**
 * Alternative discovery (self-hosted pkarr, Nostr relays) is only wired up on
 * native platforms for v1. On web we always fall back to the default discovery.
 */
export function effectiveDiscoveryMode(
	discoveryMode: DiscoveryMode
): DiscoveryMode {
	return IS_WEB ? 'default' : discoveryMode
}

export function buildDiscoveryConfigArg({
	discoveryMode,
	pkarrRelayUrl,
	dnsOrigin = '',
	nostrRelays = [],
}: DiscoveryConfigInput): DiscoveryConfigArg {
	const mode = effectiveDiscoveryMode(discoveryMode)
	const trimmedOrigin = dnsOrigin.trim()

	return {
		mode,
		pkarr_relay_url: mode === 'custom' ? pkarrRelayUrl.trim() : null,
		dns_origin:
			mode === 'custom' && trimmedOrigin.length > 0 ? trimmedOrigin : null,
		// Blank rows are how an empty relay slot looks in the editor; they must
		// not reach Rust, which rejects the whole list on any invalid entry.
		nostr_relays:
			mode === 'nostr'
				? nostrRelays.map((url) => url.trim()).filter((url) => url.length > 0)
				: [],
	}
}
