export const MAX_DISCOVERY_URL_LENGTH = 2048
export const MAX_DNS_ORIGIN_LENGTH = 253
/** Mirrors `MAX_RELAYS` in `engine/protocol/src/nostr/relays.rs`. */
export const MAX_NOSTR_RELAYS = 8
export const MAX_NOSTR_RELAY_URL_LENGTH = 2048
export const DISCOVERY_URL_INVALID_MESSAGE_KEY =
	'settings.network.discovery.urlInvalidHint'
export const DNS_ORIGIN_INVALID_MESSAGE_KEY =
	'settings.network.discovery.dnsOriginInvalidHint'
export const NOSTR_RELAY_INVALID_MESSAGE_KEY =
	'settings.network.discovery.nostrRelayInvalidHint'

function isLoopbackHost(hostname: string): boolean {
	if (hostname === 'localhost') return true
	// 127.0.0.0/8 in full, and IPv6 loopback (URL.hostname keeps the brackets).
	// The engine uses `IpAddr::is_loopback`, so `127.0.0.2` is valid there and
	// must not be rejected here.
	if (/^127(?:\.\d{1,3}){3}$/u.test(hostname)) {
		return hostname.split('.').every((part) => Number(part) <= 255)
	}
	return hostname === '[::1]'
}

/**
 * Validate a self-hosted pkarr relay URL (e.g. `https://dns.example.com/pkarr`).
 * Mirrors the relay URL rules: HTTPS is required except for loopback hosts, and
 * embedded credentials are rejected.
 */
export function isValidDiscoveryUrl(url: string): boolean {
	if (url.length === 0 || url.length > MAX_DISCOVERY_URL_LENGTH) return false
	let parsed: URL
	try {
		parsed = new URL(url)
	} catch {
		return false
	}
	if (!parsed.hostname) return false
	if (parsed.username || parsed.password) return false
	if (parsed.protocol === 'https:') return true
	if (parsed.protocol === 'http:' && isLoopbackHost(parsed.hostname))
		return true
	return false
}

export function discoveryUrlValidationMessageKey(url: string): string | null {
	return isValidDiscoveryUrl(url) ? null : DISCOVERY_URL_INVALID_MESSAGE_KEY
}

/**
 * Validate a Nostr relay URL for discovery.
 *
 * Mirrors `nostr::parse_relays` in the engine: `wss://` only, except loopback
 * `ws://` so a local relay works during development. Credentials are rejected
 * because the engine rejects them too — a URL that validates here but not
 * there would fail at node setup instead of in the field.
 */
export function isValidNostrRelayUrl(url: string): boolean {
	const trimmed = url.trim()
	if (trimmed.length === 0 || trimmed.length > MAX_NOSTR_RELAY_URL_LENGTH) {
		return false
	}
	let parsed: URL
	try {
		parsed = new URL(trimmed)
	} catch {
		return false
	}
	if (!parsed.hostname) return false
	if (parsed.username || parsed.password) return false
	if (parsed.protocol === 'wss:') return true
	if (parsed.protocol === 'ws:' && isLoopbackHost(parsed.hostname)) return true
	return false
}

export function nostrRelayValidationMessageKey(url: string): string | null {
	return isValidNostrRelayUrl(url) ? null : NOSTR_RELAY_INVALID_MESSAGE_KEY
}

/**
 * Whether two Nostr relay URLs name the same relay.
 *
 * The engine reports probe results in `Url::parse`'s serialized form, which
 * lowercases the host and drops a default port, so `wss://RELAY.example:443`
 * comes back as `wss://relay.example/`. Both sides are canonicalized the same
 * way here; anything that does not parse is compared trimmed, which keeps a
 * half-typed draft matching only itself.
 */
export function sameRelayUrl(a: string, b: string): boolean {
	const canonical = (value: string): string => {
		const trimmed = value.trim()
		try {
			// `.href` is what `Url::to_string` prints for the same input: lower
			// host, no default port, a trailing slash on a bare origin.
			return new URL(trimmed).href
		} catch {
			return trimmed
		}
	}
	return canonical(a) === canonical(b)
}

function isValidDnsOriginLabel(label: string): boolean {
	if (label.length === 0 || label.length > 63) return false
	if (!/^[a-z0-9]/i.test(label[0]) || !/[a-z0-9]$/i.test(label)) return false
	return /^[a-z0-9-]+$/i.test(label)
}

function hasDisallowedDnsOriginChar(value: string): boolean {
	for (const char of value) {
		const code = char.charCodeAt(0)
		// C0 controls (0x00-0x1f), DEL (0x7f), C1 controls (0x80-0x9f), and whitespace.
		if (code <= 0x1f || (code >= 0x7f && code <= 0x9f) || /\s/u.test(char)) {
			return true
		}
	}
	return false
}

/**
 * Validate an optional DNS origin hostname (e.g. `example.com`).
 * Empty string is valid (means HTTPS-only resolve). Rejects URL forms.
 */
export function isValidDnsOrigin(origin: string): boolean {
	const trimmed = origin.trim()
	if (trimmed.length === 0) return true
	if (trimmed.length > MAX_DNS_ORIGIN_LENGTH) return false
	if (hasDisallowedDnsOriginChar(trimmed)) return false
	if (
		trimmed.includes('://') ||
		trimmed.includes('/') ||
		trimmed.includes('@') ||
		trimmed.includes(':')
	) {
		return false
	}
	const withoutDot = trimmed.replace(/\.+$/, '')
	if (withoutDot.length === 0 || withoutDot === '.') return false
	return withoutDot.split('.').every(isValidDnsOriginLabel)
}

export function dnsOriginValidationMessageKey(origin: string): string | null {
	return isValidDnsOrigin(origin) ? null : DNS_ORIGIN_INVALID_MESSAGE_KEY
}
