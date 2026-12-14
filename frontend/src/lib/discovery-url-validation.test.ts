import assert from 'node:assert/strict'
import { describe, it } from 'node:test'
import {
	DISCOVERY_URL_INVALID_MESSAGE_KEY,
	DNS_ORIGIN_INVALID_MESSAGE_KEY,
	MAX_DISCOVERY_URL_LENGTH,
	discoveryUrlValidationMessageKey,
	dnsOriginValidationMessageKey,
	isValidDiscoveryUrl,
	isValidDnsOrigin,
	sameRelayUrl,
} from './discovery-url-validation.js'

describe('discovery (pkarr) URL validation', () => {
	it('accepts HTTPS pkarr URLs and local HTTP only', () => {
		assert.equal(isValidDiscoveryUrl('https://dns.example.com/pkarr'), true)
		assert.equal(isValidDiscoveryUrl('http://localhost:8080/pkarr'), true)
		assert.equal(isValidDiscoveryUrl('http://127.0.0.1:8080/pkarr'), true)
		assert.equal(isValidDiscoveryUrl('http://[::1]:8080/pkarr'), true)
		assert.equal(isValidDiscoveryUrl('http://dns.example.com/pkarr'), false)
	})

	it('rejects dangerous or unsupported URL schemes', () => {
		for (const url of [
			'javascript:alert(1)',
			'data:text/plain,hello',
			'ws://localhost:8080/pkarr',
			'ftp://dns.example.com/pkarr',
		]) {
			assert.equal(isValidDiscoveryUrl(url), false, url)
		}
	})

	it('rejects empty, oversized, and malformed URLs', () => {
		const tooLongUrl = `https://dns.example.com/${'a'.repeat(
			MAX_DISCOVERY_URL_LENGTH
		)}`

		assert.equal(isValidDiscoveryUrl(''), false)
		assert.equal(isValidDiscoveryUrl(tooLongUrl), false)
		assert.equal(isValidDiscoveryUrl('not a url'), false)
	})

	it('rejects embedded credentials without selecting a raw-URL message', () => {
		const url = 'https://user:secret@dns.example.com/pkarr'

		assert.equal(isValidDiscoveryUrl(url), false)
		assert.equal(
			discoveryUrlValidationMessageKey(url),
			DISCOVERY_URL_INVALID_MESSAGE_KEY
		)
		assert.equal(
			DISCOVERY_URL_INVALID_MESSAGE_KEY,
			'settings.network.discovery.urlInvalidHint'
		)
	})
})

describe('relay URL matching', () => {
	it('matches the engine’s serialized form of the same relay', () => {
		// A probe returns what `Url::parse` prints: lowercase host, no default
		// port, a trailing slash.
		assert.equal(
			sameRelayUrl('wss://RELAY.example:443', 'wss://relay.example/'),
			true
		)
		assert.equal(
			sameRelayUrl('ws://127.0.0.1:8080', 'ws://127.0.0.1:8080/'),
			true
		)
		assert.equal(
			sameRelayUrl('  wss://relay.example  ', 'wss://relay.example'),
			true
		)
	})

	it('keeps different relays apart', () => {
		assert.equal(
			sameRelayUrl('wss://relay.example', 'wss://other.example'),
			false
		)
		assert.equal(
			sameRelayUrl('wss://relay.example:8443', 'wss://relay.example'),
			false
		)
		assert.equal(sameRelayUrl('ws://127.0.0.1:8080', 'ws://127.0.0.1:8081'), false)
	})

	it('compares unparseable drafts trimmed', () => {
		assert.equal(sameRelayUrl(' wss://still/', 'wss://still/'), true)
		assert.equal(sameRelayUrl('', ''), true)
		assert.equal(sameRelayUrl('not a url', 'not a url'), true)
	})
})

describe('DNS origin validation', () => {
	it('allows empty (HTTPS-only) and hostnames', () => {
		assert.equal(isValidDnsOrigin(''), true)
		assert.equal(isValidDnsOrigin('   '), true)
		assert.equal(isValidDnsOrigin('example.com'), true)
		assert.equal(isValidDnsOrigin('dns.example.com.'), true)
	})

	it('rejects URL forms and invalid labels', () => {
		assert.equal(isValidDnsOrigin('https://example.com'), false)
		assert.equal(isValidDnsOrigin('example.com/pkarr'), false)
		assert.equal(isValidDnsOrigin('example.com:53'), false)
		assert.equal(isValidDnsOrigin('-bad.example.com'), false)
		assert.equal(
			dnsOriginValidationMessageKey('https://example.com'),
			DNS_ORIGIN_INVALID_MESSAGE_KEY
		)
	})
})
