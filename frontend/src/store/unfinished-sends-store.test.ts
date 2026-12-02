import assert from 'node:assert/strict'
import { test } from 'node:test'
import { useUnfinishedSendsStore } from './unfinished-sends-store.js'

const ctx = () => ({ isWeb: false, now: Date.now() })

test('the store holds what the rules return: re-adding a selection replaces it', () => {
	useUnfinishedSendsStore.setState({ sends: [] })
	const { add } = useUnfinishedSendsStore.getState()
	const base = { endpointId: 'e1', deviceName: 'Desktop', paths: ['/a', '/b'] }
	add({ ...base, status: 'paused' }, ctx())
	add({ ...base, status: 'failed' }, ctx())
	const { sends } = useUnfinishedSendsStore.getState()
	assert.equal(sends.length, 1)
	assert.equal(sends[0].status, 'failed')
})

test('settle and remove act on the stored records', () => {
	useUnfinishedSendsStore.setState({ sends: [] })
	const { add, settle, remove } = useUnfinishedSendsStore.getState()
	add(
		{ paths: ['/a'], endpointId: null, deviceName: null, status: 'paused' },
		ctx()
	)
	add(
		{
			paths: ['/c'],
			endpointId: 'e1',
			deviceName: 'Desktop',
			status: 'failed',
		},
		ctx()
	)
	settle(['/a'], null)
	assert.deepEqual(
		useUnfinishedSendsStore.getState().sends.map((s) => s.paths),
		[['/c']]
	)
	remove(useUnfinishedSendsStore.getState().sends[0].id)
	assert.equal(useUnfinishedSendsStore.getState().sends.length, 0)
})
