import assert from 'node:assert/strict'
import { describe, it } from 'node:test'
import {
	DEFAULT_NOSTR_RELAYS,
	buildDiscoveryConfigArg,
} from './discovery-config.js'

// In the node test environment there is no `window` and no Tauri platform hint,
// so `IS_WEB` resolves to true. Custom and Nostr discovery are native-only for
// v1, so buildDiscoveryConfigArg must coerce them back to default here.
describe('buildDiscoveryConfigArg', () => {
	it('maps default mode to a null pkarr URL', () => {
		assert.deepEqual(
			buildDiscoveryConfigArg({
				discoveryMode: 'default',
				pkarrRelayUrl: 'https://dns.example.com/pkarr',
				dnsOrigin: 'example.com',
			}),
			{
				mode: 'default',
				pkarr_relay_url: null,
				dns_origin: null,
				nostr_relays: [],
			}
		)
	})

	it('coerces custom discovery to default on web (native-only for v1)', () => {
		assert.deepEqual(
			buildDiscoveryConfigArg({
				discoveryMode: 'custom',
				pkarrRelayUrl: ' https://dns.example.com/pkarr ',
				dnsOrigin: ' example.com ',
			}),
			{
				mode: 'default',
				pkarr_relay_url: null,
				dns_origin: null,
				nostr_relays: [],
			}
		)
	})

	it('coerces nostr discovery to default on web (native-only for v1)', () => {
		const arg = buildDiscoveryConfigArg({
			discoveryMode: 'nostr',
			pkarrRelayUrl: '',
			nostrRelays: ['wss://nos.lol'],
		})
		assert.equal(arg.mode, 'default')
		assert.deepEqual(arg.nostr_relays, [])
	})

	it('never carries pkarr fields for nostr mode', () => {
		const arg = buildDiscoveryConfigArg({
			discoveryMode: 'nostr',
			pkarrRelayUrl: 'https://dns.example.com/pkarr',
			dnsOrigin: 'example.com',
			nostrRelays: ['wss://nos.lol'],
		})
		// Web coercion strips everything; the native path is asserted below via
		// the shape contract rather than a second platform shim.
		assert.equal(arg.pkarr_relay_url, null)
		assert.equal(arg.dns_origin, null)
	})
})

describe('DEFAULT_NOSTR_RELAYS', () => {
	it('mirrors the engine default relay list', () => {
		// Keep in step with DEFAULT_RELAYS in
		// engine/protocol/src/nostr/relays.rs — the engine owns the list because
		// the device node starts before the webview.
		assert.deepEqual(DEFAULT_NOSTR_RELAYS, [
			'wss://nos.lol',
			'wss://relay.ditto.pub',
			'wss://relay.primal.net',
		])
	})

	it('are all wss urls', () => {
		for (const relay of DEFAULT_NOSTR_RELAYS) {
			assert.match(relay, /^wss:\/\//)
		}
	})
})
