import assert from 'node:assert/strict'
import { test } from 'node:test'
import { pairedDeviceStep } from './added-device.js'

test('nothing is reported before the paired list hydrates', () => {
	const step = pairedDeviceStep(null, false, ['a'])
	assert.deepEqual(step, { known: null, added: null })
})

test('late hydration snapshots existing devices and marks nothing', () => {
	const hydrating = pairedDeviceStep(null, false, [])
	const hydrated = pairedDeviceStep(hydrating.known, true, ['a', 'b'])
	assert.deepEqual(hydrated, { known: ['a', 'b'], added: null })
	const later = pairedDeviceStep(hydrated.known, true, ['a', 'b'])
	assert.equal(later.added, null)
})

test('one new device after hydration is the added one', () => {
	const step = pairedDeviceStep(['a', 'b'], true, ['a', 'b', 'c'])
	assert.equal(step.added, 'c')
	assert.deepEqual(step.known, ['a', 'b', 'c'])
})

test('two new devices at once mark nothing', () => {
	const step = pairedDeviceStep(['a'], true, ['a', 'b', 'c'])
	assert.equal(step.added, null)
	// The baseline still moves on, so a later single arrival is detected.
	const next = pairedDeviceStep(step.known, true, ['a', 'b', 'c', 'd'])
	assert.equal(next.added, 'd')
})

test('an unchanged or shrinking list marks nothing', () => {
	assert.equal(pairedDeviceStep(['a', 'b'], true, ['a', 'b']).added, null)
	assert.equal(pairedDeviceStep(['a', 'b'], true, ['a']).added, null)
})
