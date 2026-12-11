export interface TransferMetadata {
	fileName: string
	fileSize: number
	/** Time on the wire, as measured by the engine. */
	duration: number
	startTime: number
	endTime: number
	downloadPath?: string
	wasStopped?: boolean
	pathType?: 'file' | 'directory' | null
	thumbnailUrl?: string
	itemCount?: number
	/** The transfer was one text message, shown in-app rather than saved. */
	isMessage?: boolean
}

export interface TransferProgress {
	bytesTransferred: number
	totalBytes: number
	speedBps: number
	percentage: number
	scope?: 'total' | 'file'
	currentFileName?: string
	fileIndex?: number
	totalFiles?: number
	etaSeconds?: number
}

export interface TicketPreviewMetadata {
	fileName: string
	itemCount: number
	size: number
	thumbnail?: string
	mimeType?: string
	items?: TicketPreviewItem[]
	/** `'text'` when the share is one short message. */
	kind?: string
	/** Start of the message. */
	textPreview?: string
}

export interface TicketPreviewItem {
	fileName: string
	size: number
	thumbnail?: string
	mimeType?: string
}

export interface SuccessScreenProps {
	metadata: TransferMetadata
	onDone: () => void
	wasStopped?: boolean
	onOpenFolder?: () => Promise<void>
	/**
	 * Hold "Open" disabled — the files are still being written to their final
	 * destination, so there is nothing to open yet.
	 */
	isOpenPending?: boolean
}
