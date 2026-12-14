import assert from 'node:assert/strict'
import { describe, it } from 'node:test'
import {
	MAX_NOSTR_RELAYS,
	isValidNostrRelayUrl,
	nostrRelayValidationMessageKey,
} from './discovery-url-validation.js'

describe('isValidNostrRelayUrl', () => {
	it('accepts wss urls', () => {
		assert.equal(isValidNostrRelayUrl('wss://nos.lol'), true)
		assert.equal(isValidNostrRelayUrl('wss://relay.example.com:8443/path'), true)
		assert.equal(isValidNostrRelayUrl('  wss://nos.lol  '), true)
	})

	it('accepts plain ws only for loopback hosts', () => {
		assert.equal(isValidNostrRelayUrl('ws://127.0.0.1:7777'), true)
		assert.equal(isValidNostrRelayUrl('ws://localhost:7777'), true)
		assert.equal(isValidNostrRelayUrl('ws://relay.example.com'), false)
	})

	it('rejects non-websocket schemes', () => {
		assert.equal(isValidNostrRelayUrl('https://nos.lol'), false)
		assert.equal(isValidNostrRelayUrl('http://127.0.0.1:7777'), false)
	})

	it('rejects credentials and malformed input', () => {
		assert.equal(isValidNostrRelayUrl('wss://user:pass@nos.lol'), false)
		assert.equal(isValidNostrRelayUrl('not a url'), false)
		assert.equal(isValidNostrRelayUrl(''), false)
		assert.equal(isValidNostrRelayUrl('   '), false)
	})

	it('rejects oversized urls', () => {
		assert.equal(
			isValidNostrRelayUrl(`wss://nos.lol/${'a'.repeat(3000)}`),
			false
		)
	})
})

describe('nostrRelayValidationMessageKey', () => {
	it('returns null for valid relays and a key for invalid ones', () => {
		assert.equal(nostrRelayValidationMessageKey('wss://nos.lol'), null)
		assert.equal(
			nostrRelayValidationMessageKey('https://nos.lol'),
			'settings.network.discovery.nostrRelayInvalidHint'
		)
	})
})

describe('MAX_NOSTR_RELAYS', () => {
	it('matches the engine cap', () => {
		// Mirrors MAX_RELAYS in engine/protocol/src/nostr/relays.rs.
		assert.equal(MAX_NOSTR_RELAYS, 8)
	})
})
