import { useSenderStore } from '@/store/sender-store'
import { invoke } from './platform-api'

/** Stages typed text as a selectable `.txt` item and returns its path. */
export async function stageTextItem(text: string): Promise<string> {
	const path = await invoke<string>('create_text_item', { text })
	useSenderStore.getState().setTextItem(path, text)
	return path
}

/** Replaces an edited text item in place; the old file is deleted. */
export async function replaceTextItem(
	oldPath: string,
	text: string
): Promise<string> {
	const path = await invoke<string>('create_text_item', { text })
	useSenderStore.getState().replaceTextItem(oldPath, path, text)
	discardTextItems([oldPath])
	return path
}

/** Best-effort: anything left behind is swept at the next launch. */
export function discardTextItems(paths: string[]): void {
	if (!paths.length) return
	void invoke('delete_text_items', { paths }).catch(() => {})
}

/**
 * Forgets every text item and returns their paths, so the caller can delete
 * the files once nothing is sharing them any more.
 */
export function takeTextItemPaths(): string[] {
	const store = useSenderStore.getState()
	const paths = Object.keys(store.textItems)
	if (paths.length || store.retiredTextPaths.length) {
		store.clearTextItems()
	}
	return paths
}
