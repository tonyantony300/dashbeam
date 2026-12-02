import assert from 'node:assert/strict'
import { test } from 'node:test'
import { recipientsToInvite } from './recipient-invites.js'

const base = {
	ticket: 'ticket-1',
	recipients: ['a', 'b', 'c'],
	results: {},
	invites: {},
}

test('no ticket or no recipients means nobody to invite', () => {
	assert.deepEqual(recipientsToInvite({ ...base, ticket: null }), [])
	assert.deepEqual(recipientsToInvite({ ...base, recipients: null }), [])
})

test('every recipient is invited on a fresh share', () => {
	assert.deepEqual(recipientsToInvite(base), ['a', 'b', 'c'])
})

test('a recipient already invited on this ticket is skipped', () => {
	const state = { ...base, invites: { a: 'ticket-1' } }
	assert.deepEqual(recipientsToInvite(state), ['b', 'c'])
})

test('an invite made on an older ticket does not count', () => {
	const state = { ...base, invites: { a: 'old-ticket' } }
	assert.deepEqual(recipientsToInvite(state), ['a', 'b', 'c'])
})

test('a recipient that already has an answer is skipped', () => {
	const state = { ...base, results: { b: true, c: false } }
	assert.deepEqual(recipientsToInvite(state), ['a'])
})
