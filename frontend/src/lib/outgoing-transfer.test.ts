import assert from 'node:assert/strict'
import { beforeEach, test } from 'node:test'
import { useSenderStore } from '../store/sender-store.js'
import type { TransferProgress } from '../types/transfer.js'
import {
	createOutgoingTransfer,
	type OutgoingTransferDeps,
	type UnfinishedRecorder,
} from './outgoing-transfer.js'

const PATH = '/videos/clip.mp4'
const sharing = {
	viewState: 'SHARING' as const,
	ticket: 'ticket',
	selectedPaths: [PATH],
	selectedPath: PATH,
	pathType: 'file' as const,
}

const progress = (bytes: number): TransferProgress => ({
	bytesTransferred: bytes,
	totalBytes: 100,
	speedBps: 10,
	percentage: bytes,
})

type Added = Parameters<UnfinishedRecorder['add']>[0]

function harness(options: { isWeb?: boolean } = {}) {
	const intervals = new Map<number, () => void>()
	const timeouts: Array<{ ms: number; run: () => void }> = []
	const commands: string[] = []
	const added: Added[] = []
	const settled: Array<{ paths: string[]; offeredToId: string | null }> = []
	let nextHandle = 1

	const deps: OutgoingTransferDeps = {
		store: useSenderStore,
		unfinished: {
			getState: () => ({
				add: (send) => {
					added.push(send)
				},
				settle: (paths, offeredToId) => {
					settled.push({ paths, offeredToId })
				},
			}),
		},
		invoke: (async (command: string) => {
			commands.push(command)
			if (command === 'get_file_size') return 1234
			if (command === 'send_items') return 'ticket'
			return undefined
		}) as OutgoingTransferDeps['invoke'],
		timers: {
			setInterval: (run) => {
				const handle = nextHandle++
				intervals.set(handle, run)
				return handle
			},
			clearInterval: (handle) => {
				intervals.delete(handle as number)
			},
			setTimeout: (run, ms) => {
				timeouts.push({ ms, run })
			},
		},
		isWeb: options.isWeb ?? false,
		sendConfig: () => ({ relay: null, discovery: null }),
		messages: {
			sharingFailed: () => ({ title: 'failed', description: 'failed' }),
			stopSharingFailed: () => ({ title: 'stop', description: 'stop' }),
		},
	}

	const transfer = createOutgoingTransfer(deps)

	/** Runs every pending progress tick, as the 50ms interval would. */
	const tick = () => {
		for (const run of [...intervals.values()]) run()
	}
	/** Fires the pending one-shot timers of the given delay. */
	const fire = (ms: number) => {
		const due = timeouts.filter((t) => t.ms === ms)
		for (const t of due) timeouts.splice(timeouts.indexOf(t), 1)
		for (const t of due) t.run()
	}

	return {
		transfer,
		intervals,
		commands,
		added,
		settled,
		tick,
		fire,
		fileSize: 1234,
	}
}

beforeEach(() => {
	useSenderStore.setState(useSenderStore.getInitialState(), true)
})

test('normal share runs start, progress, then completion to SUCCESS', async () => {
	const h = harness()
	useSenderStore.setState(sharing)

	h.transfer.onTransferStarted()
	assert.equal(useSenderStore.getState().viewState, 'TRANSPORTING')
	h.transfer.onProgress(progress(50))
	h.tick()
	assert.equal(useSenderStore.getState().transferProgress?.bytesTransferred, 50)

	const done = h.transfer.onTransferCompleted({ durationMs: 3000 })
	h.fire(10)
	await done

	const state = useSenderStore.getState()
	assert.equal(state.viewState, 'SUCCESS')
	assert.equal(state.transferMetadata?.fileName, 'clip.mp4')
	assert.equal(state.transferMetadata?.fileSize, h.fileSize)
	assert.equal(state.transferMetadata?.duration, 3000)
	assert.equal(state.transferMetadata?.wasStopped, undefined)
	assert.deepEqual(h.settled, [{ paths: [PATH], offeredToId: null }])
	assert.equal(h.intervals.size, 0)
})

test('completion is ignored after a manual stop', async () => {
	const h = harness()
	useSenderStore.setState(sharing)
	h.transfer.onTransferStarted()
	await h.transfer.stopSharing()

	await h.transfer.onTransferCompleted({ durationMs: 1 })

	const state = useSenderStore.getState()
	assert.equal(state.viewState, 'SUCCESS')
	assert.equal(state.transferMetadata?.wasStopped, true)
	assert.equal(state.transferMetadata?.fileSize, 0)
	assert.ok(!h.commands.includes('get_file_size'))
	assert.deepEqual(h.settled, [])
})

test('completion is ignored when IDLE', async () => {
	const h = harness()
	useSenderStore.setState({
		selectedPaths: [PATH],
		selectedPath: PATH,
		pathType: 'file',
	})

	await h.transfer.onTransferCompleted({ durationMs: 1 })

	const state = useSenderStore.getState()
	assert.equal(state.viewState, 'IDLE')
	assert.equal(state.transferMetadata, null)
	assert.deepEqual(h.settled, [])
})

test('failure records a failed send to the device it was offered to', () => {
	const h = harness()
	useSenderStore.setState(sharing)
	h.transfer.onTransferStarted()
	h.transfer.markOffered({ id: 'dev-1', name: 'Desk' })

	h.transfer.onTransferFailed()

	assert.deepEqual(h.added, [
		{
			paths: [PATH],
			endpointId: 'dev-1',
			deviceName: 'Desk',
			status: 'failed',
		},
	])
	const state = useSenderStore.getState()
	assert.equal(state.viewState, 'SUCCESS')
	assert.equal(state.transferMetadata?.wasStopped, true)
})

test('stop mid-transfer records a paused send', async () => {
	const h = harness()
	useSenderStore.setState(sharing)
	h.transfer.onTransferStarted()

	await h.transfer.stopSharing()

	assert.deepEqual(h.added, [
		{ paths: [PATH], endpointId: null, deviceName: null, status: 'paused' },
	])
	assert.equal(useSenderStore.getState().viewState, 'SUCCESS')
})

test('stop while merely sharing after an offer records a paused send', async () => {
	const h = harness()
	useSenderStore.setState(sharing)
	h.transfer.markOffered({ id: 'dev-2', name: 'Laptop' })

	await h.transfer.stopSharing()

	assert.deepEqual(h.added, [
		{
			paths: [PATH],
			endpointId: 'dev-2',
			deviceName: 'Laptop',
			status: 'paused',
		},
	])
	assert.equal(useSenderStore.getState().viewState, 'IDLE')
})

test('broadcast: a second receiver still gets progress after the first completed', async () => {
	const h = harness()
	useSenderStore.setState({ ...sharing, isBroadcastMode: true })

	h.transfer.onTransferStarted()
	h.transfer.onProgress(progress(40))
	h.tick()
	assert.equal(useSenderStore.getState().transferProgress?.bytesTransferred, 40)

	const done = h.transfer.onTransferCompleted({ durationMs: 100 })
	h.fire(10)
	await done
	assert.equal(h.settled.length, 1)
	assert.equal(h.intervals.size, 0)

	// Broadcast returns to listening after 2s, then a later receiver's progress must still reach the UI.
	h.fire(2000)
	assert.equal(useSenderStore.getState().viewState, 'SHARING')
	h.transfer.onProgress(progress(70))
	assert.equal(h.intervals.size, 1)
	h.tick()
	assert.equal(useSenderStore.getState().transferProgress?.bytesTransferred, 70)
})

test('stop clears the progress interval', async () => {
	const h = harness()
	useSenderStore.setState(sharing)
	h.transfer.onTransferStarted()
	assert.equal(h.intervals.size, 1)

	await h.transfer.stopSharing()

	assert.equal(h.intervals.size, 0)
})

test('a stop during the broadcast pause stays stopped', async () => {
	const h = harness()
	useSenderStore.setState({ ...sharing, isBroadcastMode: true })
	h.transfer.onTransferStarted()
	const done = h.transfer.onTransferCompleted({ durationMs: 100 })
	h.fire(10)
	await done

	await h.transfer.stopSharing()
	h.fire(2000)

	assert.equal(useSenderStore.getState().viewState, 'IDLE')
})

const peer = (
	endpointId: string,
	state: 'sending' | 'completed' | 'failed'
) => ({
	endpointId,
	bytes: state === 'completed' ? 100 : 40,
	total: 100,
	speedBps: 0,
	state,
})

test('each recipient keeps its own progress and outcome', () => {
	const h = harness()
	useSenderStore.setState({ ...sharing, isBroadcastMode: true })
	h.transfer.markOffered({ id: 'a', name: 'Laptop' })
	h.transfer.markOffered({ id: 'b', name: 'Phone' })

	h.transfer.onPeerProgress(peer('a', 'sending'))
	h.transfer.onPeerProgress(peer('b', 'failed'))
	h.transfer.onPeerProgress(peer('a', 'completed'))

	const { peerProgress } = useSenderStore.getState()
	assert.equal(peerProgress.a?.state, 'completed')
	assert.equal(peerProgress.b?.state, 'failed')
	// Only the failed recipient is kept for Resume, even in broadcast mode.
	assert.deepEqual(
		h.added.map((a) => [a.endpointId, a.status]),
		[['b', 'failed']]
	)
	assert.deepEqual(h.settled, [{ paths: [PATH], offeredToId: 'a' }])
})

test('a failed recipient that was never offered (link) is kept without a device', () => {
	const h = harness()
	useSenderStore.setState(sharing)
	h.transfer.onPeerProgress(peer('stranger', 'failed'))
	assert.deepEqual(
		h.added.map((a) => [a.endpointId, a.status]),
		[[null, 'failed']]
	)
})

test('stopping after offering to two devices records one paused send each', async () => {
	const h = harness()
	useSenderStore.setState(sharing)
	h.transfer.markOffered({ id: 'a', name: 'Laptop' })
	h.transfer.markOffered({ id: 'b', name: 'Phone' })
	await h.transfer.stopSharing()
	assert.deepEqual(
		h.added.map((a) => a.endpointId),
		['a', 'b']
	)
})

test('a finished share keeps its recipients until Done clears them', async () => {
	const h = harness()
	useSenderStore.setState({
		...sharing,
		recipients: ['dev-1'],
		results: { 'dev-1': true },
		invites: { 'dev-1': 'ticket' },
	})
	h.transfer.onTransferStarted()
	const done = h.transfer.onTransferCompleted({ durationMs: 1 })
	h.fire(10)
	await done

	const finished = useSenderStore.getState()
	assert.equal(finished.viewState, 'SUCCESS')
	assert.deepEqual(finished.recipients, ['dev-1'])

	await h.transfer.stopSharing()

	const state = useSenderStore.getState()
	assert.equal(state.viewState, 'IDLE')
	assert.equal(state.recipients, null)
	assert.deepEqual(state.results, {})
	assert.deepEqual(state.invites, {})
})
