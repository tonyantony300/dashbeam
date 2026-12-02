/**
 * Rules for unfinished sends: a paused or failed send the user can Resume.
 * Plain state transitions with injected inputs (clock, web flag, path check),
 * so they run under node:test. The zustand store only holds and persists the
 * records these functions return.
 */

/**
 * A send that was paused or failed, kept so it can be offered again, or one
 * queued for an offline device (the Outbox), sent once the device is online.
 * Fields after `at` were added later: records persisted before them load
 * without them, so every reader treats them as optional.
 */
export interface UnfinishedSend {
	id: string
	paths: string[]
	/** Paired device the send was offered to, if any. */
	endpointId: string | null
	deviceName: string | null
	status: 'paused' | 'failed' | 'queued'
	at: number
	/** Queued only: when the user last answered "still send?". */
	confirmedAt?: number
	/** Queued only: a source file was moved or deleted since queueing. */
	missing?: boolean
}

export type UnfinishedInput = Pick<
	UnfinishedSend,
	'paths' | 'endpointId' | 'deviceName' | 'status'
>

export interface RecordContext {
	/** Web file handles vanish on reload, so nothing is recorded or kept there. */
	isWeb: boolean
	now: number
}

/** Must match FILE_CACHE_MAX_AGE_MS in NativeUtils.kt: Android deletes staged copies after this. */
export const UNFINISHED_SEND_MAX_AGE_MS = 7 * 24 * 60 * 60 * 1000
const MAX_ENTRIES = 10
/** Queued sends are the user's to discard, so only a sanity cap applies. */
const MAX_QUEUED = 50
/** A queued send this old asks "still send?" before it goes out. */
export const QUEUED_CONFIRM_AFTER_MS = 7 * 24 * 60 * 60 * 1000

const samePaths = (a: string[], b: string[]) => {
	const set = new Set(a)
	return set.size === new Set(b).size && b.every((path) => set.has(path))
}

/** A finished send of `sentPaths` settles this record; a device's record only if that device was offered it. */
const isSettledBy = (
	send: UnfinishedSend,
	sentPaths: string[],
	offeredToId: string | null
): boolean => {
	if (!samePaths(send.paths, sentPaths)) return false
	return !send.endpointId || offeredToId === send.endpointId
}

const isSameSend = (a: UnfinishedInput, b: UnfinishedInput) =>
	a.endpointId === b.endpointId && samePaths(a.paths, b.paths)

/** Paused and failed records expire; queued ones never do, they ask instead. */
const pruneSends = (sends: UnfinishedSend[], now: number): UnfinishedSend[] => {
	const queued = sends.filter((s) => s.status === 'queued').slice(0, MAX_QUEUED)
	const rest = sends
		.filter(
			(s) => s.status !== 'queued' && now - s.at < UNFINISHED_SEND_MAX_AGE_MS
		)
		.slice(0, MAX_ENTRIES)
	return sends.filter((s) => queued.includes(s) || rest.includes(s))
}

/**
 * Records a stopped, failed or queued send, one record per selection and device.
 * Re-recording replaces the record but keeps the original `at`, so the record
 * cannot outlive Android's copy. A queued send stays queued until it is
 * delivered or discarded: a failed or stopped attempt is retried the next time
 * its device comes online.
 */
export function recordSend(
	sends: UnfinishedSend[],
	input: UnfinishedInput,
	ctx: RecordContext
): UnfinishedSend[] {
	if (ctx.isWeb || input.paths.length === 0) return sends
	const live = pruneSends(sends, ctx.now)
	const previous = live.find((s) => isSameSend(s, input))
	const rest = live.filter((s) => !isSameSend(s, input))
	const keepQueued = previous?.status === 'queued'
	return pruneSends(
		[
			{
				...input,
				status: keepQueued ? 'queued' : input.status,
				confirmedAt: previous?.confirmedAt,
				id: previous?.id ?? crypto.randomUUID(),
				at: previous?.at ?? ctx.now,
			},
			...rest,
		],
		ctx.now
	)
}

/** A queued send that waited a week asks before it goes out. */
export function needsConfirm(send: UnfinishedSend, now: number): boolean {
	return (
		send.status === 'queued' &&
		now - (send.confirmedAt ?? send.at) >= QUEUED_CONFIRM_AFTER_MS
	)
}

/**
 * The queued send to start now: its device is online, its files were not found
 * missing, it does not wait on "still send?", and it was not already tried
 * during this online stretch of its device.
 */
export function nextDueSend(
	sends: UnfinishedSend[],
	ctx: {
		now: number
		isOnline(endpointId: string): boolean
		tried: Set<string>
	}
): UnfinishedSend | null {
	return (
		sends.find(
			(s) =>
				s.status === 'queued' &&
				s.endpointId !== null &&
				!s.missing &&
				!ctx.tried.has(s.id) &&
				!needsConfirm(s, ctx.now) &&
				ctx.isOnline(s.endpointId)
		) ?? null
	)
}

/** "Still send?" answered yes: the week starts again and missing files are re-checked. */
export function confirmSend(
	sends: UnfinishedSend[],
	id: string,
	now: number
): UnfinishedSend[] {
	return sends.map((s) =>
		s.id === id ? { ...s, confirmedAt: now, missing: false } : s
	)
}

export function markMissing(
	sends: UnfinishedSend[],
	id: string
): UnfinishedSend[] {
	return sends.map((s) => (s.id === id ? { ...s, missing: true } : s))
}

/** A finished send removes the records it covers. */
export function settleSends(
	sends: UnfinishedSend[],
	sentPaths: string[],
	offeredToId: string | null
): UnfinishedSend[] {
	return sends.filter((s) => !isSettledBy(s, sentPaths, offeredToId))
}

/** Records loaded from storage: none on web, where they can never be resumed. */
export function restoreSends(
	persisted: UnfinishedSend[],
	ctx: RecordContext
): UnfinishedSend[] {
	return ctx.isWeb ? [] : pruneSends(persisted, ctx.now)
}

export interface ResumeDeps {
	/** Rejects when the path no longer exists. */
	checkPath(path: string): Promise<unknown>
	/** Offers the send again; the caller starts it. */
	offer(send: UnfinishedSend): void
	/** Tells the user the files are gone. The record is kept, so it can still be discarded. */
	reportMissing(): void
}

/**
 * Offers a send again only if every file is still there. Missing files leave the
 * record in place (a removable drive may just be unplugged) and delete nothing.
 */
export async function resumeUnfinishedSend(
	send: UnfinishedSend,
	deps: ResumeDeps
): Promise<boolean> {
	const present = await Promise.all(
		send.paths.map((path) =>
			deps.checkPath(path).then(
				() => true,
				() => false
			)
		)
	)
	if (!present.every(Boolean)) {
		deps.reportMissing()
		return false
	}
	deps.offer(send)
	return true
}
