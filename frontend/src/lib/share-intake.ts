/**
 * Share-sheet intake and the cache-copy lifecycle it shares with manual picks
 * on Android and iOS. The React, Tauri and store wiring lives in
 * hooks/useShareIntake.ts; everything here runs against injected dependencies
 * so it can be tested under node:test. Keep it free of runtime imports:
 * type-only imports are fine.
 */

export interface CopyJob {
	cancelJob(): Promise<void>
}

export interface CopyHandlers {
	onStart(path: string, size: bigint): void
	onEvent(event: { progress: number }): void
	onComplete(paths: string[]): void
	onError(message: string): void
}

/** Starts one platform copy. Resolves null when there is nothing to copy. */
export type StartCopy = (
	handlers: CopyHandlers,
	onTarget: (endpointId: string) => void
) => Promise<CopyJob | null>

/** The copy progress dialog's state; the app's copy store implements it. */
export interface CopyUi {
	begin(fileName: string, totalBytes: string): void
	setProgress(progress: number): void
	setCancel(cancel: (() => Promise<void>) | null): void
	end(): void
}

const fileNameOf = (path: string) =>
	path.split(/[/\\]/).filter(Boolean).pop() || path

/**
 * Runs one copy into the cache and resolves once it is handled. `onPaths` runs
 * only on success; a failed or cancelled copy never reaches it, so the caller's
 * selection and target stay as they were.
 */
export async function copyToCache(
	start: StartCopy,
	ui: CopyUi,
	onPaths: (paths: string[]) => Promise<void>,
	onError: (message: string) => void,
	onTarget: (endpointId: string) => void = () => {}
): Promise<void> {
	let open = true
	let job: CopyJob | null = null
	let resolveDone: () => void = () => {}
	const done = new Promise<void>((resolve) => {
		resolveDone = resolve
	})

	// The first terminal event wins; late callbacks from a finished or cancelled copy are ignored.
	const close = (): boolean => {
		if (!open) return false
		open = false
		ui.setCancel(null)
		ui.end()
		return true
	}
	const fail = (message: string) => {
		if (!close()) return
		onError(message)
		resolveDone()
	}

	try {
		job = await start(
			{
				onStart: (path, size) => {
					if (open) ui.begin(fileNameOf(path), size.toString())
				},
				onEvent: (event) => {
					if (open) ui.setProgress(event.progress)
				},
				onComplete: (paths) => {
					if (!close()) return
					onPaths(paths)
						.catch((error) => onError(String(error)))
						.finally(resolveDone)
				},
				onError: fail,
			},
			onTarget
		)
	} catch (error) {
		fail(String(error))
		return done
	}

	if (!job) {
		if (close()) resolveDone()
		return done
	}

	const handle = job
	if (open) {
		ui.setCancel(async () => {
			if (!close()) return
			try {
				await handle.cancelJob()
			} catch (error) {
				console.error('Failed to cancel copy:', error)
			} finally {
				resolveDone()
			}
		})
	}
	return done
}

export interface ShareIntakeDeps {
	/** False while a send is active: the share stays queued until the sender is idle. */
	isSenderIdle(): boolean
	/** A manual pick is copying: the share waits for it. */
	isCopying(): boolean
	startShare: StartCopy
	ui: CopyUi
	/** Replaces the sender's selection with the copied paths. */
	applyPaths(paths: string[]): Promise<void>
	setPendingTarget(endpointId: string): void
	showSendScreen(): void
	reportError(message: string): void
}

export interface ShareIntake {
	/** Consumes queued shares. A call made during a drain is picked up when it ends. */
	drain(): Promise<void>
}

export function createShareIntake(deps: ShareIntakeDeps): ShareIntake {
	let draining = false
	let requested = false

	async function consumeOne(): Promise<void> {
		let target: string | null = null
		await copyToCache(
			deps.startShare,
			deps.ui,
			async (paths) => {
				await deps.applyPaths(paths)
				// Shared straight to a device: the sender starts and offers it.
				if (target) deps.setPendingTarget(target)
				deps.showSendScreen()
			},
			deps.reportError,
			(endpointId) => {
				target = endpointId
			}
		)
	}

	async function drain(): Promise<void> {
		if (draining) {
			requested = true
			return
		}
		draining = true
		try {
			do {
				requested = false
				if (deps.isSenderIdle() && !deps.isCopying()) await consumeOne()
			} while (requested)
		} finally {
			draining = false
		}
	}

	return { drain }
}
