import assert from 'node:assert/strict'
import { describe, it } from 'node:test'
import { usePairedInviteStore } from './paired-invite-store.js'

const invite = {
	blob_ticket: 't',
	file_count: 3,
	total_size: 10,
	sender_name: 'Sara',
	remote_endpoint_id: 'abc',
}

describe('paired invite store', () => {
	it('dismissing keeps the offer pending', () => {
		const s = usePairedInviteStore.getState()
		s.setInvite(invite)
		s.setDismissed(true)
		const after = usePairedInviteStore.getState()
		assert.equal(after.invite, invite)
		assert.equal(after.dismissed, true)
	})

	it('a new invite pops up again, clearing the offer resets dismissal', () => {
		const s = usePairedInviteStore.getState()
		s.setDismissed(true)
		s.setInvite(invite)
		assert.equal(usePairedInviteStore.getState().dismissed, false)
		s.setDismissed(true)
		s.setInvite(null)
		assert.equal(usePairedInviteStore.getState().dismissed, false)
	})
})
