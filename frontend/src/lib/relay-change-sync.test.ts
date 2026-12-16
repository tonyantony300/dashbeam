import assert from 'node:assert/strict'
import { describe, it } from 'node:test'
import {
	type NetworkSettingsSnapshot,
	canSyncNetworkSettings,
	hasUnappliedNetworkChanges,
	sameNetworkSettings,
	seedAppliedSnapshot,
	shouldFlushOnLeave,
} from './relay-change-sync.js'

describe('canSyncNetworkSettings', () => {
	it('defers an unconfirmed switch to custom discovery while still in settings', () => {
		assert.equal(
			canSyncNetworkSettings({
				inSettings: true,
				relayWarning: false,
				discoveryWarning: true,
			}),
			false
		)
	})

	it('defers an unconfirmed switch to custom discovery on leave too', () => {
		assert.equal(
			canSyncNetworkSettings({
				inSettings: false,
				relayWarning: false,
				discoveryWarning: true,
			}),
			false
		)
	})

	it('syncs edits on an already-confirmed custom mode while in settings', () => {
		assert.equal(
			canSyncNetworkSettings({
				inSettings: true,
				relayWarning: false,
				discoveryWarning: false,
			}),
			true
		)
	})

	it('lets the dialog decide when leaving with a pending relay warning', () => {
		assert.equal(
			canSyncNetworkSettings({
				inSettings: false,
				relayWarning: true,
				discoveryWarning: false,
			}),
			false
		)
		assert.equal(
			canSyncNetworkSettings({
				inSettings: true,
				relayWarning: true,
				discoveryWarning: false,
			}),
			true
		)
	})

	it('syncs the exit flush when nothing is waiting on the dialog', () => {
		assert.equal(
			canSyncNetworkSettings({
				inSettings: false,
				relayWarning: false,
				discoveryWarning: false,
			}),
			true
		)
	})
})

function settings(
	overrides: Partial<NetworkSettingsSnapshot> = {}
): NetworkSettingsSnapshot {
	return {
		relayMode: 'custom',
		relayUrls: ['https://a.example.com'],
		relayAuthToken: '',
		relayFallback: 'strict',
		discoveryMode: 'default',
		pkarrRelayUrl: '',
		dnsOrigin: '',
		nostrRelays: [],
		...overrides,
	}
}

describe('sameNetworkSettings', () => {
	it('treats identical snapshots as equal', () => {
		assert.equal(sameNetworkSettings(settings(), settings()), true)
	})

	it('ignores surrounding whitespace on the pkarr URL and DNS origin', () => {
		assert.equal(
			sameNetworkSettings(
				settings({ pkarrRelayUrl: ' https://dns.example.com/pkarr ' }),
				settings({ pkarrRelayUrl: 'https://dns.example.com/pkarr' })
			),
			true
		)
	})

	it('compares relay lists in order', () => {
		assert.equal(
			sameNetworkSettings(
				settings({ relayUrls: ['https://a.example.com', 'https://b.example.com'] }),
				settings({ relayUrls: ['https://b.example.com', 'https://a.example.com'] })
			),
			false
		)
	})

	it('detects a change in any field', () => {
		const base = settings()
		const changes: Partial<NetworkSettingsSnapshot>[] = [
			{ relayMode: 'default' },
			{ relayUrls: ['https://b.example.com'] },
			{ relayAuthToken: 'secret' },
			{ relayFallback: 'public' },
			{ discoveryMode: 'nostr' },
			{ pkarrRelayUrl: 'https://dns.example.com/pkarr' },
			{ dnsOrigin: 'example.com' },
			{ nostrRelays: ['wss://nos.lol'] },
		]
		for (const change of changes) {
			assert.equal(
				sameNetworkSettings(settings(change), base),
				false,
				JSON.stringify(change)
			)
		}
	})
})

describe('hasUnappliedNetworkChanges', () => {
	it('has nothing to push before any sync ran', () => {
		assert.equal(hasUnappliedNetworkChanges(settings(), null), false)
	})

	it('has nothing to push when the current config is applied', () => {
		assert.equal(hasUnappliedNetworkChanges(settings(), settings()), false)
	})

	it('pushes the entry value back after an intermediate one was applied', () => {
		// Entry A, debounce applies B, user restores A: the node holds B, so
		// the restored A must be sent even though it matches the entry snapshot.
		const entry = settings()
		const applied = settings({ relayUrls: ['https://b.example.com'] })
		assert.equal(hasUnappliedNetworkChanges(entry, applied), true)
	})

	it('pushes an edit away from the applied config', () => {
		const applied = settings({ relayUrls: ['https://b.example.com'] })
		const current = settings({ relayUrls: ['https://c.example.com'] })
		assert.equal(hasUnappliedNetworkChanges(current, applied), true)
	})

	it('detects discovery-only edits', () => {
		const applied = settings()
		const current = settings({
			discoveryMode: 'custom',
			pkarrRelayUrl: 'https://dns.example.com/pkarr',
		})
		assert.equal(hasUnappliedNetworkChanges(current, applied), true)
	})
})

describe('seedAppliedSnapshot', () => {
	it('seeds an accepted baseline from the current config on the first visit', () => {
		const current = settings()
		assert.deepEqual(seedAppliedSnapshot(null, current), current)
	})

	it('keeps the accepted baseline when settings are reopened', () => {
		// Node runs B, the tabs show A with a correction to A still pending:
		// reopening Settings must not claim the node already runs A.
		const accepted = settings({ relayUrls: ['https://b.example.com'] })
		const current = settings({ relayUrls: ['https://a.example.com'] })
		assert.deepEqual(seedAppliedSnapshot(accepted, current), accepted)
	})
})

describe('shouldFlushOnLeave', () => {
	it('flushes a pending edit when navigation out of settings cancelled the timer', () => {
		assert.equal(
			shouldFlushOnLeave({ leavingSettings: true, didSyncOnLeave: false }),
			true
		)
	})

	it('skips the flush after the dialog confirmed and synced itself', () => {
		assert.equal(
			shouldFlushOnLeave({ leavingSettings: true, didSyncOnLeave: true }),
			false
		)
	})

	it('keeps applying edits while settings stay open', () => {
		assert.equal(
			shouldFlushOnLeave({ leavingSettings: false, didSyncOnLeave: false }),
			false
		)
	})
})
