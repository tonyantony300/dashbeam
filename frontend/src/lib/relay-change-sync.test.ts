import assert from 'node:assert/strict'
import { describe, it } from 'node:test'
import {
	canSyncNetworkSettings,
	createSerialSyncQueue,
	hasUnappliedNetworkChanges,
	type NetworkSettingsSnapshot,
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
		discoveryMode: 'custom',
		pkarrRelayUrl: 'https://d.example.com/pkarr',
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
				settings({
					relayUrls: ['https://a.example.com', 'https://b.example.com'],
				}),
				settings({
					relayUrls: ['https://b.example.com', 'https://a.example.com'],
				})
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

const A = settings({ pkarrRelayUrl: 'https://a.example.com/pkarr' })
const B = settings({ pkarrRelayUrl: 'https://b.example.com/pkarr' })
const C = settings({ pkarrRelayUrl: 'https://c.example.com/pkarr' })
const D = settings({ pkarrRelayUrl: 'https://d.example.com/pkarr' })

type Deferred = {
	promise: Promise<void>
	resolve: () => void
}

function deferred(): Deferred {
	let resolve: () => void = () => {}
	const promise = new Promise<void>((settle) => {
		resolve = settle
	})
	return { promise, resolve }
}

/**
 * A fake node: `send` records the configuration and blocks until the test
 * opens that request's gate, so two requests can be sequenced against each
 * other. `createSerialSyncQueue` starts the first send synchronously, so a
 * gate is pushed before `request` returns.
 */
function queueHarness({
	current,
	rejected,
}: {
	current: NetworkSettingsSnapshot
	/** Configurations the node refuses. Everything else is accepted. */
	rejected: NetworkSettingsSnapshot[]
}) {
	const live = { current }
	const sent: NetworkSettingsSnapshot[] = []
	const gates: Deferred[] = []
	const accepted: NetworkSettingsSnapshot[] = []
	const queue = createSerialSyncQueue({
		send: async (snapshot) => {
			const gate = deferred()
			gates.push(gate)
			sent.push(snapshot)
			await gate.promise
			return !rejected.includes(snapshot)
		},
		onAccepted: (snapshot) => accepted.push(snapshot),
		isCurrent: (snapshot) => sameNetworkSettings(snapshot, live.current),
	})
	return { queue, live, sent, gates, accepted }
}

async function settle() {
	await new Promise((resolve) => setImmediate(resolve))
}

/** pkarr URLs in send order, hand-checked against each test's scenario. */
function sentUrls(sent: NetworkSettingsSnapshot[]): string[] {
	return sent.map((snapshot) => snapshot.pkarrRelayUrl)
}

describe('createSerialSyncQueue', () => {
	it('records an accepted config even when a newer request already failed', async () => {
		// Node ends on B while C is rejected: restoring A must still be pending.
		const { queue, live, sent, gates, accepted } = queueHarness({
			current: A,
			rejected: [C],
		})
		live.current = C

		queue.request(B)
		queue.request(C)
		assert.deepEqual(sentUrls(sent), ['https://b.example.com/pkarr'])

		gates[0].resolve()
		await settle()
		assert.equal(sent.length, 2, 'the waiting C is sent once B settles')
		gates[1].resolve()
		await settle()

		assert.deepEqual(accepted, [B])
		assert.equal(hasUnappliedNetworkChanges(live.current, B), true)
	})

	it('sends only the latest edit once the in-flight request settles', async () => {
		const { queue, live, sent, gates } = queueHarness({
			current: A,
			rejected: [],
		})

		queue.request(B)
		live.current = C
		queue.request(D)
		queue.request(C)
		assert.deepEqual(sentUrls(sent), ['https://b.example.com/pkarr'])

		gates[0].resolve()
		await settle()

		assert.deepEqual(sentUrls(sent), [
			'https://b.example.com/pkarr',
			'https://c.example.com/pkarr',
		])
	})

	it('drops a pending edit the user already moved past', async () => {
		const { queue, live, sent, gates, accepted } = queueHarness({
			current: A,
			rejected: [],
		})

		queue.request(B)
		queue.request(C)
		live.current = A
		gates[0].resolve()
		await settle()

		assert.deepEqual(sentUrls(sent), ['https://b.example.com/pkarr'])
		assert.deepEqual(accepted, [B])
	})

	it('does not resend the configuration already in flight', async () => {
		const { queue, sent, gates } = queueHarness({
			current: A,
			rejected: [],
		})

		queue.request(B)
		queue.request(B)
		assert.deepEqual(sentUrls(sent), ['https://b.example.com/pkarr'])

		gates[0].resolve()
		await settle()

		assert.deepEqual(sentUrls(sent), ['https://b.example.com/pkarr'])
	})

	it('retries a rejected config that is still the current one', async () => {
		const { queue, live, sent, gates, accepted } = queueHarness({
			current: A,
			rejected: [B],
		})

		queue.request(B)
		live.current = B
		gates[0].resolve()
		await settle()
		assert.deepEqual(accepted, [], 'a rejected config is not recorded')

		queue.request(B)
		assert.equal(sent.length, 2, 'a rejected config is not stuck in flight')
		gates[1].resolve()
		await settle()
		assert.deepEqual(accepted, [], 'still rejected, still not recorded')
	})

	it('records an accepted retry of a config the node rejected earlier', async () => {
		const { queue, gates, accepted } = queueHarness({
			current: B,
			rejected: [C],
		})
		queue.request(C)
		gates[0].resolve()
		await settle()
		assert.deepEqual(accepted, [])

		queue.request(B)
		gates[1].resolve()
		await settle()
		assert.deepEqual(accepted, [B])
	})

	it('reports a rejected config without recording it', async () => {
		const live = { current: B }
		const rejected: NetworkSettingsSnapshot[] = []
		const queue = createSerialSyncQueue({
			send: async () => false,
			onAccepted: () => {},
			onRejected: (snapshot) => rejected.push(snapshot),
			isCurrent: (snapshot) => sameNetworkSettings(snapshot, live.current),
		})

		queue.request(B)
		await settle()

		assert.deepEqual(rejected, [B])
	})
})
