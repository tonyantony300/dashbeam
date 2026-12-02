import assert from 'node:assert/strict'
import { test } from 'node:test'
import { RELAY_GRACE_MS, shouldShowFirewallHint } from './firewall-hint.js'
import type { PeerProgress } from './transfer-events.js'

const now = 100_000
const peer = (over: Partial<PeerProgress> = {}): PeerProgress => ({
	endpointId: 'lan-peer',
	bytes: 1,
	total: 10,
	speedBps: 1,
	state: 'sending',
	route: 'relay',
	relaySince: now - RELAY_GRACE_MS,
	...over,
})
const base = {
	isWindows: true,
	dismissed: false,
	nearbyIds: new Set(['lan-peer']),
	peers: [peer()],
	now,
}

test('shows for a nearby peer stuck on the relay past the grace period', () => {
	assert.equal(shouldShowFirewallHint(base), true)
})

test('hidden once dismissed or off Windows', () => {
	assert.equal(shouldShowFirewallHint({ ...base, dismissed: true }), false)
	assert.equal(shouldShowFirewallHint({ ...base, isWindows: false }), false)
})

test('hidden for peers not seen nearby', () => {
	assert.equal(shouldShowFirewallHint({ ...base, nearbyIds: new Set() }), false)
})

test('hidden within the grace period, on a direct route or after the send', () => {
	const within = peer({ relaySince: now - RELAY_GRACE_MS + 1 })
	const local = peer({ route: 'local', relaySince: undefined })
	const done = peer({ state: 'completed' })
	for (const p of [within, local, done])
		assert.equal(shouldShowFirewallHint({ ...base, peers: [p] }), false)
})
