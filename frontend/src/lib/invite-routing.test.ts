import assert from 'node:assert/strict'
import { describe, it } from 'node:test'
import {
	canOfferInvite,
	decideInvite,
	isKnownPairedEndpoint,
	parseInvitePayload,
	parseInviteResponsePayload,
	parseJsonObject,
} from './invite-routing.js'
import type { PairedDevice } from './pairing-api.js'

describe('canOfferInvite', () => {
	it('lets a second recipient be offered while the first is sent', () => {
		assert.equal(canOfferInvite({ a: 'sent' }, 'b'), true)
		assert.equal(canOfferInvite({ a: 'sending' }, 'b'), true)
	})

	it('blocks only the same device while its own invite is sending or sent', () => {
		assert.equal(canOfferInvite({ a: 'sending' }, 'a'), false)
		assert.equal(canOfferInvite({ a: 'sent' }, 'a'), false)
		assert.equal(canOfferInvite({ a: 'failed' }, 'a'), true)
		assert.equal(canOfferInvite({}, 'a'), true)
	})
})

const device = (
	endpoint_id: string,
	overrides: Partial<PairedDevice> = {}
): PairedDevice => ({
	endpoint_id,
	display_name: 'Peer',
	device_type: 'laptop',
	os: 'macos',
	paired_at: 1,
	last_seen_at: 1,
	pairing_status: 'active',
	online: true,
	trusted: true,
	...overrides,
})

const invite = (remote_endpoint_id: unknown) => ({
	blob_ticket: 'ticket',
	file_count: 1,
	total_size: 10,
	sender_name: 'Sender',
	remote_endpoint_id: remote_endpoint_id as string,
})

const TRUSTED = device('abc')

describe('decideInvite routing table', () => {
	it('known, trusted, active: auto-accept queue and auto-accepted notice', () => {
		assert.deepEqual(decideInvite(invite('abc'), [TRUSTED]), {
			surface: 'auto-accept',
			notice: 'invite-auto-accepted',
		})
	})

	it('known, not trusted: paired dialog and paired notice', () => {
		assert.deepEqual(
			decideInvite(invite('abc'), [device('abc', { trusted: false })]),
			{ surface: 'paired-dialog', notice: 'invite-paired' }
		)
	})

	it('known, trusted, unpaired-remotely: paired dialog, not auto-accepted', () => {
		assert.deepEqual(
			decideInvite(invite('abc'), [
				device('abc', { pairing_status: 'unpaired-remotely' }),
			]),
			{ surface: 'paired-dialog', notice: 'invite-paired' }
		)
	})

	it('known, trusted, stale-local-identity: paired dialog, not auto-accepted', () => {
		assert.deepEqual(
			decideInvite(invite('abc'), [
				device('abc', { pairing_status: 'stale-local-identity' }),
			]),
			{ surface: 'paired-dialog', notice: 'invite-paired' }
		)
	})

	it('known, offline but active and trusted: still auto-accepted', () => {
		assert.deepEqual(
			decideInvite(invite('abc'), [device('abc', { online: false })]),
			{ surface: 'auto-accept', notice: 'invite-auto-accepted' }
		)
	})

	it('unknown endpoint: nearby dialog and nearby notice, whatever the trust list', () => {
		assert.deepEqual(decideInvite(invite('zzz'), [TRUSTED]), {
			surface: 'nearby-dialog',
			notice: 'invite-nearby',
		})
	})

	it('empty device list (hydration timed out): unknown, so nearby', () => {
		assert.deepEqual(decideInvite(invite('abc'), []), {
			surface: 'nearby-dialog',
			notice: 'invite-nearby',
		})
	})

	it('matches the known device case-insensitively', () => {
		assert.deepEqual(decideInvite(invite('ABC'), [TRUSTED]), {
			surface: 'auto-accept',
			notice: 'invite-auto-accepted',
		})
	})

	it('does not trim: padded id is unknown (shouldAutoAccept trims, so only the known rule decides)', () => {
		assert.deepEqual(decideInvite(invite(' abc '), [TRUSTED]), {
			surface: 'nearby-dialog',
			notice: 'invite-nearby',
		})
	})

	it('empty-string id is unknown and shows the nearby dialog, as before', () => {
		assert.deepEqual(decideInvite(invite(''), [TRUSTED]), {
			surface: 'nearby-dialog',
			notice: 'invite-nearby',
		})
	})

	it('missing id: no in-app surface, nearby notice (dialogs threw on it before)', () => {
		assert.deepEqual(decideInvite(invite(undefined), [TRUSTED]), {
			surface: null,
			notice: 'invite-nearby',
		})
	})

	it('non-string id that matches a trusted device: no surface, auto notice', () => {
		assert.deepEqual(decideInvite(invite(5), [device('5')]), {
			surface: null,
			notice: 'invite-auto-accepted',
		})
	})
})

describe('isKnownPairedEndpoint', () => {
	it('is case-insensitive and does not trim', () => {
		assert.equal(isKnownPairedEndpoint([TRUSTED], 'ABC'), true)
		assert.equal(isKnownPairedEndpoint([TRUSTED], ' abc'), false)
		assert.equal(isKnownPairedEndpoint([], 'abc'), false)
	})
})

describe('parseInvitePayload', () => {
	it('returns the object from JSON text', () => {
		const payload = invite('abc')
		assert.deepEqual(parseInvitePayload(JSON.stringify(payload)), payload)
	})

	it('rejects invalid JSON', () => {
		assert.equal(parseInvitePayload('{not json'), null)
	})

	it('rejects JSON that is not an object', () => {
		assert.equal(parseInvitePayload('null'), null)
		assert.equal(parseInvitePayload('5'), null)
		assert.equal(parseInvitePayload('"text"'), null)
	})

	it('rejects non-JSON raw values (undefined, object)', () => {
		assert.equal(parseInvitePayload(undefined), null)
		assert.equal(parseInvitePayload({}), null)
	})

	it('accepts an array, as the listeners always have (fields are not validated)', () => {
		assert.deepEqual(parseInvitePayload('[]'), [])
	})
})

describe('parseInviteResponsePayload', () => {
	it('returns a declined response', () => {
		assert.deepEqual(
			parseInviteResponsePayload(
				JSON.stringify({ endpoint_id: 'abc', response: 'declined' })
			),
			{ endpoint_id: 'abc', response: 'declined' }
		)
	})

	it('rejects malformed JSON and non-objects', () => {
		assert.equal(parseInviteResponsePayload('{'), null)
		assert.equal(parseInviteResponsePayload('null'), null)
		assert.equal(parseInviteResponsePayload('true'), null)
	})
})

describe('parseJsonObject', () => {
	it('is the shared object check used for other pairing events', () => {
		assert.deepEqual(parseJsonObject('{"display_name":"x"}'), {
			display_name: 'x',
		})
		assert.equal(parseJsonObject('"x"'), null)
	})
})
