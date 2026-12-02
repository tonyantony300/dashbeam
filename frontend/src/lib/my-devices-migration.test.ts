import assert from 'node:assert/strict'
import { test } from 'node:test'
import {
	LEGACY_MY_DEVICES_KEY,
	migrateLegacyMyDevices,
	parseLegacyMyDevices,
} from './my-devices-migration.js'

function memoryStorage(value: string | null) {
	const data = new Map<string, string>()
	if (value != null) data.set(LEGACY_MY_DEVICES_KEY, value)
	return {
		data,
		getItem: (k: string) => data.get(k) ?? null,
		removeItem: (k: string) => void data.delete(k),
	}
}

test('parses the persisted zustand shape and ignores junk', () => {
	assert.deepEqual(
		parseLegacyMyDevices('{"state":{"ids":["a",1,"b"]},"version":0}'),
		['a', 'b']
	)
	assert.deepEqual(parseLegacyMyDevices('not json'), [])
	assert.deepEqual(parseLegacyMyDevices(null), [])
})

test('marks still-paired legacy ids mine and drops the old list', async () => {
	const storage = memoryStorage('{"state":{"ids":["AA","gone"]}}')
	const marked: string[] = []
	const wrote = await migrateLegacyMyDevices(
		['aa', 'bb'],
		async (id) => void marked.push(id),
		storage
	)
	assert.equal(wrote, true)
	assert.deepEqual(marked, ['AA'])
	assert.equal(storage.data.has(LEGACY_MY_DEVICES_KEY), false)
})

test('keeps the old list when a write fails so it retries later', async () => {
	const storage = memoryStorage('{"state":{"ids":["aa"]}}')
	await migrateLegacyMyDevices(
		['aa'],
		async () => {
			throw new Error('node down')
		},
		storage
	)
	assert.equal(storage.data.has(LEGACY_MY_DEVICES_KEY), true)
})
