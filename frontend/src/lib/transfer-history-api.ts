/**
 * Tauri surface for the transfer history the Rust shell records. Stubbed on web
 * (see `platform-api.ts`), so callers need no platform branch.
 */
import { invoke } from './platform-api'
import type { TransferRecord } from './transfer-history'

export function listTransferHistory(): Promise<TransferRecord[]> {
	return invoke<TransferRecord[]>('list_transfer_history')
}

export function clearTransferHistory(): Promise<void> {
	return invoke<void>('clear_transfer_history')
}

/**
 * Where a row's files are now, or `null` when nothing it recorded is still
 * there. Resolved against the filesystem, so a folder emptied after the
 * transfer answers honestly. Desktop only — Android paths are labels, not
 * locations, so callers there open through `history-open-target` instead.
 */
export function transferOpenTarget(id: string): Promise<string | null> {
	return invoke<string | null>('transfer_open_target', { id })
}
