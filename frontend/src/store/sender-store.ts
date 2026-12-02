import { create } from 'zustand'
import type { AlertDialogState, AlertType } from '../types/ui'
import type { TransferMetadata, TransferProgress } from '../types/transfer'

// Define explicit view states for predictable UI rendering
export type SenderViewState = 'IDLE' | 'SHARING' | 'TRANSPORTING' | 'SUCCESS'

export interface SenderStore {
	// View state (replaces isSharing, isTransporting, isCompleted)
	viewState: SenderViewState

	// Transfer data
	ticket: string | null
	selectedPaths: string[]
	selectedPath: string | null
	pathType: 'file' | 'directory' | null
	/** Typed text behind a selected path, keyed by that path. */
	textItems: Record<string, string>
	/** Text paths an edit replaced; an undo must not bring them back. */
	retiredTextPaths: string[]
	thumbnailUrl: string | null
	transferMetadata: TransferMetadata | null
	transferProgress: TransferProgress | null

	// UI flags
	isLoading: boolean
	copySuccess: boolean
	isBroadcastMode: boolean
	alertDialog: AlertDialogState
	activeConnectionCount: number

	// Actions
	setViewState: (state: SenderViewState) => void
	setTicket: (ticket: string | null) => void
	setSelectedPaths: (paths: string[]) => void
	addSelectedPaths: (paths: string[]) => void
	removeSelectedPaths: (paths: string[]) => void
	setSelectedPath: (path: string | null) => void
	setTextItem: (path: string, text: string) => void
	/** Swap an edited text item in place, keeping its position. */
	replaceTextItem: (oldPath: string, newPath: string, text: string) => void
	clearTextItems: () => void
	setPathType: (type: 'file' | 'directory' | null) => void
	setThumbnailUrl: (url: string | null) => void
	setTransferMetadata: (metadata: TransferMetadata | null) => void
	setTransferProgress: (progress: TransferProgress | null) => void
	setIsLoading: (loading: boolean) => void
	setCopySuccess: (success: boolean) => void
	setIsBroadcastMode: (enabled: boolean) => void
	toggleBroadcastMode: () => void
	setAlertDialog: (dialog: AlertDialogState) => void
	setActiveConnectionCount: (count: number) => void
	showAlert: (title: string, description: string, type?: AlertType) => void
	closeAlert: () => void

	// Complex state transitions
	resetToIdle: () => void
	resetForBroadcast: () => void
}

export const useSenderStore = create<SenderStore>()((set) => ({
	// Initial state
	viewState: 'IDLE',
	ticket: null,
	selectedPaths: [],
	selectedPath: null,
	pathType: null,
	textItems: {},
	retiredTextPaths: [],
	thumbnailUrl: null,
	transferMetadata: null,
	transferProgress: null,
	isLoading: false,
	copySuccess: false,
	isBroadcastMode: false,
	activeConnectionCount: 0,
	alertDialog: {
		isOpen: false,
		title: '',
		description: '',
		type: 'info',
	},

	// Actions — simple setters
	setViewState: (viewState) => {
		set({ viewState })
	},
	setTicket: (ticket) => set({ ticket }),
	setSelectedPaths: (selectedPaths) =>
		set({
			selectedPaths,
			selectedPath: selectedPaths[0] ?? null,
		}),
	addSelectedPaths: (paths) =>
		set((state) => {
			const deduped = new Set(state.selectedPaths)
			for (const path of paths) {
				deduped.add(path)
			}
			const selectedPaths = Array.from(deduped)
			return {
				selectedPaths,
				selectedPath: selectedPaths[0] ?? null,
			}
		}),
	removeSelectedPaths: (paths) =>
		set((state) => {
			const removed = new Set(paths)
			const selectedPaths = state.selectedPaths.filter(
				(item) => !removed.has(item)
			)
			return {
				selectedPaths,
				selectedPath: selectedPaths[0] ?? null,
				pathType: selectedPaths.length ? state.pathType : null,
			}
		}),
	setSelectedPath: (selectedPath) =>
		set({ selectedPath, selectedPaths: selectedPath ? [selectedPath] : [] }),
	setTextItem: (path, text) =>
		set((state) => ({ textItems: { ...state.textItems, [path]: text } })),
	replaceTextItem: (oldPath, newPath, text) =>
		set((state) => {
			const { [oldPath]: _replaced, ...rest } = state.textItems
			const selectedPaths = state.selectedPaths.map((path) =>
				path === oldPath ? newPath : path
			)
			return {
				textItems: { ...rest, [newPath]: text },
				retiredTextPaths: [...state.retiredTextPaths, oldPath],
				selectedPaths,
				selectedPath: selectedPaths[0] ?? null,
			}
		}),
	clearTextItems: () => set({ textItems: {}, retiredTextPaths: [] }),
	setPathType: (pathType) => set({ pathType }),
	setThumbnailUrl: (thumbnailUrl) => set({ thumbnailUrl }),
	setTransferMetadata: (transferMetadata) => {
		set({ transferMetadata })
	},
	setTransferProgress: (transferProgress) => set({ transferProgress }),
	setIsLoading: (isLoading) => set({ isLoading }),
	setCopySuccess: (copySuccess) => set({ copySuccess }),
	setIsBroadcastMode: (isBroadcastMode) => set({ isBroadcastMode }),
	toggleBroadcastMode: () =>
		set((state) => ({ isBroadcastMode: !state.isBroadcastMode })),
	setAlertDialog: (alertDialog) => set({ alertDialog }),
	setActiveConnectionCount: (activeConnectionCount) =>
		set({ activeConnectionCount }),

	showAlert: (title, description, type = 'info') =>
		set({
			alertDialog: {
				isOpen: true,
				title,
				description,
				type,
			},
		}),

	closeAlert: () =>
		set((state) => ({
			alertDialog: {
				...state.alertDialog,
				isOpen: false,
			},
		})),

	// Complex state transitions
	resetToIdle: () => {
		set({
			viewState: 'IDLE',
			ticket: null,
			selectedPaths: [],
			selectedPath: null,
			pathType: null,
			textItems: {},
			retiredTextPaths: [],
			thumbnailUrl: null,
			transferMetadata: null,
			transferProgress: null,
			isLoading: false,
			isBroadcastMode: false,
			activeConnectionCount: 0,
		})
	},

	resetForBroadcast: () => {
		set({
			viewState: 'SHARING',
			transferMetadata: null,
			transferProgress: null,
			thumbnailUrl: null,
			activeConnectionCount: 0,
		})
	},
}))
