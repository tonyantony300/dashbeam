import assert from 'node:assert/strict'
import { describe, it } from 'node:test'
import {
	migratePersistedNostrRelays,
	relayDraftToCommit,
} from './nostr-relay-settings.js'

describe('relayDraftToCommit', () => {
	it('keeps an all-blank draft local', () => {
		assert.equal(relayDraftToCommit([]), null)
		assert.equal(relayDraftToCommit(['']), null)
		assert.equal(relayDraftToCommit(['', '   ']), null)
	})

	it('keeps a draft with an invalid relay local', () => {
		assert.equal(
			relayDraftToCommit(['wss://nos.lol', 'ws://relay.example.com']),
			null
		)
		assert.equal(relayDraftToCommit(['not a url']), null)
	})

	it('commits trimmed valid relays and drops blank rows', () => {
		assert.deepEqual(
			relayDraftToCommit([' wss://nos.lol ', '', 'wss://relay.ditto.pub']),
			['wss://nos.lol', 'wss://relay.ditto.pub']
		)
	})
})

describe('migratePersistedNostrRelays', () => {
	it('leaves a missing legacy field unset so the store default applies', () => {
		assert.equal(migratePersistedNostrRelays(undefined), undefined)
	})

	it('keeps explicit empty or blank lists instead of selecting defaults', () => {
		assert.deepEqual(migratePersistedNostrRelays([]), [])
		assert.deepEqual(migratePersistedNostrRelays(['']), [''])
	})

	it('preserves a saved relay list', () => {
		assert.deepEqual(
			migratePersistedNostrRelays(['wss://private.example.com']),
			['wss://private.example.com']
		)
	})

	it('turns malformed persisted values into an empty list', () => {
		assert.deepEqual(migratePersistedNostrRelays(null), [])
		assert.deepEqual(migratePersistedNostrRelays({}), [])
	})
})
