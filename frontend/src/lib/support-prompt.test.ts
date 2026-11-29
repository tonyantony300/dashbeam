import assert from 'node:assert/strict'
import { test } from 'node:test'
import type { TransferMetadata } from '../types/transfer.js'
import {
	DONATED_QUIET_MS,
	GOOD_TRANSFER_BYTES,
	GOOD_TRANSFER_SPEED_BPS,
	initialSupportPromptState,
	isGoodTransfer,
	MIN_BYTES_FOR_SPEED,
	PROMPT_COOLDOWN_MS,
	parseSupportPromptState,
	type SupportPromptState,
	shouldShowSupportPrompt,
} from './support-prompt.js'

const NOW = 1_800_000_000_000
const MIB = 1024 * 1024

function transfer(fileSize: number, duration: number): TransferMetadata {
	return {
		fileName: 'file.bin',
		fileSize,
		duration,
		startTime: NOW - duration,
		endTime: NOW,
	}
}

/** Big enough to qualify on size alone. */
const BIG = transfer(GOOD_TRANSFER_BYTES, 600_000)
const SMALL_SLOW = transfer(10 * MIB, 10_000)

function state(overrides: Partial<SupportPromptState>): SupportPromptState {
	return { ...initialSupportPromptState, ...overrides }
}

test('2 GiB qualifies regardless of speed', () => {
	assert.equal(isGoodTransfer(BIG), true)
	assert.equal(
		isGoodTransfer(transfer(GOOD_TRANSFER_BYTES - 1, 600_000)),
		false
	)
})

test('25 MiB/s qualifies once the transfer is at least 100 MiB', () => {
	// 100 MiB in 4 s = 25 MiB/s exactly.
	assert.equal(isGoodTransfer(transfer(MIN_BYTES_FOR_SPEED, 4000)), true)
	assert.equal(isGoodTransfer(transfer(MIN_BYTES_FOR_SPEED, 4001)), false)
	// Fast but tiny: too noisy to count.
	assert.equal(isGoodTransfer(transfer(MIN_BYTES_FOR_SPEED - 1, 1)), false)
	assert.ok(GOOD_TRANSFER_SPEED_BPS === 25 * MIB)
})

test('stopped or zero-duration transfers never qualify on speed', () => {
	assert.equal(isGoodTransfer({ ...BIG, wasStopped: true }), false)
	assert.equal(isGoodTransfer(transfer(500 * MIB, 0)), false)
})

test('first prompt needs three completed transfers', () => {
	assert.equal(
		shouldShowSupportPrompt(state({ completedCount: 2 }), BIG, NOW),
		false
	)
	assert.equal(
		shouldShowSupportPrompt(state({ completedCount: 3 }), BIG, NOW),
		true
	)
})

test('a slow, small transfer never prompts', () => {
	assert.equal(
		shouldShowSupportPrompt(state({ completedCount: 50 }), SMALL_SLOW, NOW),
		false
	)
})

test('prompts are spaced by 10 transfers and 14 days', () => {
	const shown = {
		completedAtLastShown: 5,
		lastShownAt: NOW - PROMPT_COOLDOWN_MS,
	}
	assert.equal(
		shouldShowSupportPrompt(state({ ...shown, completedCount: 14 }), BIG, NOW),
		false
	)
	assert.equal(
		shouldShowSupportPrompt(state({ ...shown, completedCount: 15 }), BIG, NOW),
		true
	)
	assert.equal(
		shouldShowSupportPrompt(
			state({ ...shown, completedCount: 40, lastShownAt: NOW - 1000 }),
			BIG,
			NOW
		),
		false
	)
})

test('a donation click keeps it quiet for 180 days', () => {
	const base = { completedCount: 30 }
	assert.equal(
		shouldShowSupportPrompt(
			state({ ...base, donateClickedAt: NOW - DONATED_QUIET_MS + 1 }),
			BIG,
			NOW
		),
		false
	)
	assert.equal(
		shouldShowSupportPrompt(
			state({ ...base, donateClickedAt: NOW - DONATED_QUIET_MS }),
			BIG,
			NOW
		),
		true
	)
})

test("don't ask again is permanent", () => {
	assert.equal(
		shouldShowSupportPrompt(
			state({ completedCount: 1000, optedOut: true }),
			BIG,
			NOW
		),
		false
	)
})

test('stored state parses defensively', () => {
	assert.deepEqual(parseSupportPromptState(null), initialSupportPromptState)
	assert.deepEqual(parseSupportPromptState('{oops'), initialSupportPromptState)
	assert.deepEqual(
		parseSupportPromptState(
			JSON.stringify({ completedCount: 7, lastShownAt: 'x', optedOut: 1 })
		),
		{ ...initialSupportPromptState, completedCount: 7 }
	)
})
