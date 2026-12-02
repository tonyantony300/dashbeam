import assert from 'node:assert/strict'
import { test } from 'node:test'
import {
	type CopyHandlers,
	type CopyUi,
	createShareIntake,
	type StartCopy,
} from './share-intake.js'

const tick = () => new Promise<void>((resolve) => setImmediate(resolve))

interface FakeUi extends CopyUi {
	active: boolean
	cancel: (() => Promise<void>) | null
}

function fakeUi(): FakeUi {
	const ui: FakeUi = {
		active: false,
		cancel: null,
		begin() {
			ui.active = true
		},
		setProgress() {},
		setCancel(cancel) {
			ui.cancel = cancel
		},
		end() {
			ui.active = false
			ui.cancel = null
		},
	}
	return ui
}

function harness(options: { idle?: boolean } = {}) {
	const ui = fakeUi()
	// Each entry is one queued share; endpointId is the device it was aimed at, if any.
	const queue: Array<{ endpointId: string | null }> = []
	const state = { idle: options.idle ?? true }
	let handlers: CopyHandlers | null = null
	const log = {
		starts: 0,
		cancelled: 0,
		applied: [] as string[][],
		targets: [] as string[],
		sendScreens: 0,
		errors: [] as string[],
	}

	const startShare: StartCopy = async (copyHandlers, onTarget) => {
		const next = queue.shift()
		if (!next) return null
		log.starts += 1
		handlers = copyHandlers
		if (next.endpointId) onTarget(next.endpointId)
		return {
			cancelJob: async () => {
				log.cancelled += 1
			},
		}
	}

	const intake = createShareIntake({
		isSenderIdle: () => state.idle,
		isCopying: () => ui.active,
		startShare,
		ui,
		applyPaths: async (paths) => {
			log.applied.push(paths)
		},
		setPendingTarget: (endpointId) => {
			log.targets.push(endpointId)
		},
		showSendScreen: () => {
			log.sendScreens += 1
		},
		reportError: (message) => {
			log.errors.push(message)
		},
	})

	const live = (): CopyHandlers => {
		if (!handlers) throw new Error('no copy in flight')
		return handlers
	}

	return { intake, ui, queue, state, log, live }
}

test('a finished copy replaces the selection and sets the target', async () => {
	const h = harness()
	h.queue.push({ endpointId: 'endpoint-1' })

	const drained = h.intake.drain()
	h.live().onStart('/cache/photo.jpg', 10n)
	h.live().onComplete(['/cache/photo.jpg'])
	await drained

	assert.deepEqual(h.log.applied, [['/cache/photo.jpg']])
	assert.deepEqual(h.log.targets, ['endpoint-1'])
	assert.equal(h.log.sendScreens, 1)
	assert.equal(h.ui.active, false)
})

test('a failed copy leaves the selection and target untouched', async () => {
	const h = harness()
	h.queue.push({ endpointId: 'endpoint-1' })

	const drained = h.intake.drain()
	h.live().onStart('/cache/photo.jpg', 10n)
	h.live().onError('disk full')
	await drained

	assert.deepEqual(h.log.applied, [])
	assert.deepEqual(h.log.targets, [])
	assert.equal(h.log.sendScreens, 0)
	assert.deepEqual(h.log.errors, ['disk full'])
	assert.equal(h.ui.active, false)
})

test('a cancelled copy leaves the selection untouched and ignores a late result', async () => {
	const h = harness()
	h.queue.push({ endpointId: 'endpoint-1' })

	const drained = h.intake.drain()
	await tick()
	assert.ok(h.ui.cancel, 'cancel is offered once the copy job exists')
	await h.ui.cancel()
	h.live().onComplete(['/cache/late.jpg'])
	await drained

	assert.equal(h.log.cancelled, 1)
	assert.deepEqual(h.log.applied, [])
	assert.deepEqual(h.log.targets, [])
	assert.equal(h.ui.active, false)
})

test('one consumption at a time; a share arriving meanwhile is picked up after', async () => {
	const h = harness()
	h.queue.push({ endpointId: null }, { endpointId: null })

	const first = h.intake.drain()
	const second = h.intake.drain()
	assert.equal(h.log.starts, 1, 'the second drain must not start a copy')

	h.live().onStart('/cache/a.jpg', 1n)
	h.live().onComplete(['/cache/a.jpg'])
	await tick()
	assert.equal(h.log.starts, 2, 'the queued share is consumed afterwards')

	h.live().onComplete(['/cache/b.jpg'])
	await Promise.all([first, second])
	assert.deepEqual(h.log.applied, [['/cache/a.jpg'], ['/cache/b.jpg']])
})

test('a share waits while a send is active and is consumed once idle', async () => {
	const h = harness({ idle: false })
	h.queue.push({ endpointId: null })

	await h.intake.drain()
	assert.equal(h.log.starts, 0)
	assert.equal(h.queue.length, 1)

	h.state.idle = true
	const drained = h.intake.drain()
	h.live().onComplete(['/cache/a.jpg'])
	await drained

	assert.equal(h.log.starts, 1)
	assert.deepEqual(h.log.applied, [['/cache/a.jpg']])
})

test('an empty queue does nothing', async () => {
	const h = harness()

	await h.intake.drain()

	assert.equal(h.log.starts, 0)
	assert.deepEqual(h.log.applied, [])
	assert.deepEqual(h.log.targets, [])
	assert.equal(h.log.sendScreens, 0)
	assert.deepEqual(h.log.errors, [])
	assert.equal(h.ui.active, false)
})
