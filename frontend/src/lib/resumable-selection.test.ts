import assert from 'node:assert/strict'
import { test } from 'node:test'
import {
	confirmSend,
	markMissing,
	needsConfirm,
	nextDueSend,
	QUEUED_CONFIRM_AFTER_MS,
	type RecordContext,
	recordSend,
	restoreSends,
	resumeUnfinishedSend,
	settleSends,
	UNFINISHED_SEND_MAX_AGE_MS,
	type UnfinishedSend,
} from './resumable-selection.js'

const NOW = 1_000_000_000_000
const desktop: RecordContext = { isWeb: false, now: NOW }
const base = {
	endpointId: 'e1',
	deviceName: 'Desktop',
	status: 'paused' as const,
}

const send = (id: string, at: number): UnfinishedSend => ({
	id,
	paths: [`/tmp/${id}`],
	endpointId: null,
	deviceName: null,
	status: 'paused',
	at,
})

test('pruning drops sends past the cache lifetime and caps the list', () => {
	const fresh = Array.from({ length: 12 }, (_, i) => send(String(i), NOW - i))
	const stale = send('old', NOW - UNFINISHED_SEND_MAX_AGE_MS)
	const kept = recordSend(
		[...fresh, stale],
		{ ...base, paths: ['/new'] },
		desktop
	)
	assert.equal(kept.length, 10)
	assert.ok(!kept.some((s) => s.id === 'old'))
})

test('recording the same selection again replaces its record but keeps the original age', () => {
	const first = recordSend([], { ...base, paths: ['/a', '/b'] }, desktop)
	const later = { isWeb: false, now: NOW + 60_000 }
	const again = recordSend(
		first,
		{ ...base, paths: ['/b', '/a'], status: 'failed' },
		later
	)
	assert.equal(again.length, 1)
	assert.equal(again[0].status, 'failed')
	assert.equal(again[0].at, NOW)
	assert.equal(again[0].id, first[0].id)
})

test('a record that has aged out is not revived by re-recording its selection', () => {
	const old = recordSend([], { ...base, paths: ['/a'] }, desktop)
	const much = { isWeb: false, now: NOW + UNFINISHED_SEND_MAX_AGE_MS }
	const again = recordSend(old, { ...base, paths: ['/a'] }, much)
	assert.equal(again.length, 1)
	assert.equal(again[0].at, much.now)
})

test('nothing is recorded on web or for an empty selection', () => {
	const web: RecordContext = { isWeb: true, now: NOW }
	assert.deepEqual(recordSend([], { ...base, paths: ['/a'] }, web), [])
	assert.deepEqual(recordSend([], { ...base, paths: [] }, desktop), [])
})

test('a finished send settles records for the same paths in any order', () => {
	const records = recordSend(
		[],
		{ ...base, endpointId: null, deviceName: null, paths: ['/a', '/b'] },
		desktop
	)
	assert.deepEqual(settleSends(records, ['/b', '/a'], null), [])
	assert.equal(settleSends(records, ['/a'], null).length, 1)
})

test('a send to a different device leaves a record offered to another device', () => {
	const records = recordSend([], { ...base, paths: ['/a'] }, desktop)
	assert.equal(settleSends(records, ['/a'], 'e2').length, 1)
	assert.equal(settleSends(records, ['/a'], null).length, 1)
	assert.equal(settleSends(records, ['/a'], 'e1').length, 0)
})

test('settle removes only the records the finished send covers', () => {
	let records = recordSend(
		[],
		{ ...base, endpointId: null, paths: ['/a'] },
		desktop
	)
	records = recordSend(records, { ...base, paths: ['/c'] }, desktop)
	assert.deepEqual(
		settleSends(records, ['/a'], null).map((s) => s.paths),
		[['/c']]
	)
})

test('records loaded on web are dropped, since they can never be resumed', () => {
	const persisted = [send('1', NOW)]
	assert.deepEqual(restoreSends(persisted, { isWeb: true, now: NOW }), [])
	assert.equal(restoreSends(persisted, desktop).length, 1)
})

test('records loaded from storage are pruned by age', () => {
	const persisted = [
		send('old', NOW - UNFINISHED_SEND_MAX_AGE_MS),
		send('new', NOW),
	]
	assert.deepEqual(
		restoreSends(persisted, desktop).map((s) => s.id),
		['new']
	)
})

test('resume offers the send when every file is still there', async () => {
	const offered: string[] = []
	let missing = 0
	const ok = await resumeUnfinishedSend(send('1', NOW), {
		checkPath: async () => undefined,
		offer: (s) => offered.push(s.id),
		reportMissing: () => missing++,
	})
	assert.equal(ok, true)
	assert.deepEqual(offered, ['1'])
	assert.equal(missing, 0)
})

test('resume does not start when a file is missing, and reports it', async () => {
	const checked: string[] = []
	const offered: string[] = []
	let missing = 0
	const record = { ...send('1', NOW), paths: ['/a', '/unplugged/b'] }
	const ok = await resumeUnfinishedSend(record, {
		checkPath: async (path) => {
			checked.push(path)
			if (path.startsWith('/unplugged')) throw new Error('not found')
		},
		offer: (s) => offered.push(s.id),
		reportMissing: () => missing++,
	})
	assert.equal(ok, false)
	assert.deepEqual(checked, ['/a', '/unplugged/b'])
	assert.deepEqual(offered, [])
	assert.equal(missing, 1)
})

const queued = {
	endpointId: 'e1',
	deviceName: 'Phone',
	status: 'queued' as const,
}

test('each device gets its own record for the same selection', () => {
	let records = recordSend(
		[],
		{ ...base, paths: ['/a'], status: 'failed' },
		desktop
	)
	records = recordSend(
		records,
		{ ...base, endpointId: 'e2', paths: ['/a'], status: 'failed' },
		desktop
	)
	assert.equal(records.length, 2)
	assert.equal(settleSends(records, ['/a'], 'e2').length, 1)
})

test('queued sends never age out, unlike paused ones', () => {
	const records = recordSend([], { ...queued, paths: ['/q'] }, desktop)
	const later = NOW + 30 * UNFINISHED_SEND_MAX_AGE_MS
	assert.equal(restoreSends(records, { isWeb: false, now: later }).length, 1)
})

test('a queued send stays queued when an attempt fails or is stopped', () => {
	const records = recordSend([], { ...queued, paths: ['/q'] }, desktop)
	for (const status of ['failed', 'paused'] as const) {
		const again = recordSend(
			records,
			{ ...queued, paths: ['/q'], status },
			desktop
		)
		assert.equal(again[0].status, 'queued')
		assert.equal(again[0].id, records[0].id)
	}
})

test('after a week a queued send asks first, and a yes starts a new week', () => {
	const [record] = recordSend([], { ...queued, paths: ['/q'] }, desktop)
	assert.equal(needsConfirm(record, NOW + QUEUED_CONFIRM_AFTER_MS - 1), false)
	const week = NOW + QUEUED_CONFIRM_AFTER_MS
	assert.equal(needsConfirm(record, week), true)
	const [confirmed] = confirmSend([record], record.id, week)
	assert.equal(needsConfirm(confirmed, week + 1), false)
	assert.equal(needsConfirm({ ...record, status: 'paused' }, week), false)
})

test('the next due send needs an online device, present files and no pending question', () => {
	const records = recordSend([], { ...queued, paths: ['/q'] }, desktop)
	const ctx = (online: boolean, now = NOW) => ({
		now,
		isOnline: () => online,
		tried: new Set<string>(),
	})
	assert.equal(nextDueSend(records, ctx(false)), null)
	assert.equal(nextDueSend(records, ctx(true))?.id, records[0].id)
	assert.equal(
		nextDueSend(markMissing(records, records[0].id), ctx(true)),
		null
	)
	assert.equal(
		nextDueSend(records, ctx(true, NOW + QUEUED_CONFIRM_AFTER_MS)),
		null
	)
	assert.equal(
		nextDueSend(records, { ...ctx(true), tried: new Set([records[0].id]) }),
		null
	)
	const paused = recordSend([], { ...base, paths: ['/p'] }, desktop)
	assert.equal(nextDueSend(paused, ctx(true)), null)
})

test('two sends recorded in the same millisecond get different ids', () => {
	const first = recordSend([], { ...base, paths: ['/a'] }, desktop)
	const both = recordSend(
		first,
		{ ...base, endpointId: 'e2', paths: ['/a'] },
		desktop
	)
	assert.equal(both.length, 2)
	assert.notEqual(both[0].id, both[1].id)
})

test('records persisted before the outbox existed still load', () => {
	const legacy = [
		{
			id: '1',
			paths: ['/a'],
			endpointId: 'e1',
			deviceName: 'D',
			status: 'failed',
			at: NOW,
		},
	]
	const [restored] = restoreSends(legacy as UnfinishedSend[], desktop)
	assert.equal(restored.status, 'failed')
	assert.equal(needsConfirm(restored, NOW + QUEUED_CONFIRM_AFTER_MS), false)
})
