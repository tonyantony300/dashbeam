/**
 * One-time move of the old UI-only "my devices" list (zustand-persisted under
 * this key) into the engine's per-device `relationship`.
 */
export const LEGACY_MY_DEVICES_KEY = 'dashbeam-my-devices'

/** Endpoint ids from the persisted `{ state: { ids } }` value; [] if unreadable. */
export function parseLegacyMyDevices(raw: string | null): string[] {
	if (!raw) return []
	try {
		const ids = (JSON.parse(raw) as { state?: { ids?: unknown } })?.state?.ids
		return Array.isArray(ids)
			? ids.filter((id): id is string => typeof id === 'string')
			: []
	} catch {
		return []
	}
}

/**
 * Marks each legacy id still paired as `mine`, then drops the old list once
 * every write succeeded. Returns whether anything was written.
 */
export async function migrateLegacyMyDevices(
	pairedIds: string[],
	setMine: (endpointId: string) => Promise<unknown>,
	storage: Pick<Storage, 'getItem' | 'removeItem'> = localStorage
): Promise<boolean> {
	const legacy = parseLegacyMyDevices(storage.getItem(LEGACY_MY_DEVICES_KEY))
	if (legacy.length === 0) return false
	const paired = new Set(pairedIds.map((id) => id.toLowerCase()))
	const todo = legacy.filter((id) => paired.has(id.toLowerCase()))
	const results = await Promise.allSettled(todo.map((id) => setMine(id)))
	if (results.every((r) => r.status === 'fulfilled')) {
		storage.removeItem(LEGACY_MY_DEVICES_KEY)
	}
	return todo.length > 0
}
