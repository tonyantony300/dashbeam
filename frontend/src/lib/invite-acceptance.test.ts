import assert from 'node:assert/strict'
import { describe, it } from 'node:test'
import {
	type AcceptPairedInviteResult,
	acceptInviteAndAcknowledge,
} from './invite-acceptance.js'

function harness(result: AcceptPairedInviteResult | Error) {
	const events: string[] = []
	return {
		events,
		run(options?: {
			onAccepted?: () => void
			acknowledge?: () => Promise<void>
		}) {
			return acceptInviteAndAcknowledge({
				accept: async (onAccepted) => {
					events.push('accept:start')
					if (result instanceof Error) throw result
					if (result === 'accepted') {
						events.push('accept:local')
						onAccepted()
					}
					events.push(`accept:${result}`)
					return result
				},
				onAccepted: () => {
					events.push('accepted:ui')
					options?.onAccepted?.()
				},
				acknowledge:
					options?.acknowledge ??
					(async () => {
						events.push('acknowledge')
					}),
			})
		},
	}
}

describe('acceptInviteAndAcknowledge', () => {
	it('acknowledges only after local acceptance has begun', async () => {
		const { events, run } = harness('accepted')
		const outcome = await run()
		assert.equal(outcome, 'accepted')
		assert.deepEqual(events, [
			'accept:start',
			'accept:local',
			'accepted:ui',
			'acknowledge',
			'accept:accepted',
		])
	})

	it('does not acknowledge or update the UI when the receiver is busy', async () => {
		const { events, run } = harness('busy')
		const outcome = await run()
		assert.equal(outcome, 'busy')
		assert.deepEqual(events, ['accept:start', 'accept:busy'])
	})

	it('does not acknowledge a failed acceptance', async () => {
		const { events, run } = harness('failed')
		const outcome = await run()
		assert.equal(outcome, 'failed')
		assert.deepEqual(events, ['accept:start', 'accept:failed'])
	})

	it('does not acknowledge if acceptance resolves without starting locally', async () => {
		const events: string[] = []
		const outcome = await acceptInviteAndAcknowledge({
			accept: async () => {
				events.push('accept')
				return 'accepted'
			},
			onAccepted: () => events.push('accepted:ui'),
			acknowledge: async () => {
				events.push('acknowledge')
			},
		})
		assert.equal(outcome, 'failed')
		assert.deepEqual(events, ['accept'])
	})

	it('turns a thrown acceptance error into a failed result without acknowledging', async () => {
		const { events, run } = harness(new Error('boom'))
		const outcome = await run()
		assert.equal(outcome, 'failed')
		assert.deepEqual(events, ['accept:start'])
	})

	it('treats a failed best-effort acknowledgement as accepted locally', async () => {
		const { events, run } = harness('accepted')
		const outcome = await run({
			acknowledge: async () => {
				events.push('acknowledge')
				throw new Error('offline')
			},
		})
		assert.equal(outcome, 'accepted')
		assert.ok(events.includes('accepted:ui'))
	})
})
