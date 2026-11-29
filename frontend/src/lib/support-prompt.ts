import type { TransferMetadata } from '../types/transfer'

const DAY_MS = 24 * 60 * 60 * 1000
const MIB = 1024 * 1024

/** Same binary units the success screen displays. */
export const GOOD_TRANSFER_BYTES = 2 * 1024 * MIB
export const GOOD_TRANSFER_SPEED_BPS = 25 * MIB
/** Below this, a short transfer's rate is too noisy to count as "fast". */
export const MIN_BYTES_FOR_SPEED = 100 * MIB

/** Completed transfers before the prompt can appear at all. */
export const MIN_TOTAL_TRANSFERS = 3
/** Completed transfers between two prompts. */
export const TRANSFERS_BETWEEN_PROMPTS = 10
export const PROMPT_COOLDOWN_MS = 14 * DAY_MS
/** Quiet period after someone clicks a donation link. */
export const DONATED_QUIET_MS = 180 * DAY_MS

export type SupportPromptState = {
	completedCount: number
	completedAtLastShown: number
	lastShownAt: number | null
	donateClickedAt: number | null
	optedOut: boolean
}

export const initialSupportPromptState: SupportPromptState = {
	completedCount: 0,
	completedAtLastShown: 0,
	lastShownAt: null,
	donateClickedAt: null,
	optedOut: false,
}

export function calculateAverageSpeed(
	fileSizeBytes: number,
	durationMs: number
): number {
	if (durationMs <= 0) return 0
	return fileSizeBytes / (durationMs / 1000)
}

export function isGoodTransfer(metadata: TransferMetadata): boolean {
	if (metadata.wasStopped) return false
	if (metadata.fileSize >= GOOD_TRANSFER_BYTES) return true
	return (
		metadata.fileSize >= MIN_BYTES_FOR_SPEED &&
		calculateAverageSpeed(metadata.fileSize, metadata.duration) >=
			GOOD_TRANSFER_SPEED_BPS
	)
}

export function shouldShowSupportPrompt(
	state: SupportPromptState,
	metadata: TransferMetadata,
	now: number
): boolean {
	if (state.optedOut) return false
	if (!isGoodTransfer(metadata)) return false
	if (state.completedCount < MIN_TOTAL_TRANSFERS) return false
	if (
		state.donateClickedAt !== null &&
		now - state.donateClickedAt < DONATED_QUIET_MS
	) {
		return false
	}
	if (state.lastShownAt !== null) {
		if (
			state.completedCount - state.completedAtLastShown <
			TRANSFERS_BETWEEN_PROMPTS
		) {
			return false
		}
		if (now - state.lastShownAt < PROMPT_COOLDOWN_MS) return false
	}
	return true
}

/** Restores a stored state, falling back field by field on anything malformed. */
export function parseSupportPromptState(
	raw: string | null
): SupportPromptState {
	if (!raw) return { ...initialSupportPromptState }
	try {
		const value = JSON.parse(raw) as Partial<Record<string, unknown>>
		const count = (v: unknown) =>
			typeof v === 'number' && Number.isFinite(v) && v >= 0 ? v : 0
		const time = (v: unknown) =>
			typeof v === 'number' && Number.isFinite(v) ? v : null
		return {
			completedCount: count(value.completedCount),
			completedAtLastShown: count(value.completedAtLastShown),
			lastShownAt: time(value.lastShownAt),
			donateClickedAt: time(value.donateClickedAt),
			optedOut: value.optedOut === true,
		}
	} catch {
		return { ...initialSupportPromptState }
	}
}
