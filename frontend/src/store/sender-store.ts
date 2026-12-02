import { create } from 'zustand'
import type { AlertDialogState, AlertType } from '../types/ui'
import type { TransferMetadata, TransferProgress } from '../types/transfer'
import type { PeerProgress } from '../lib/transfer-events'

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
	thumbnailUrl: string | null
	transferMetadata: TransferMetadata | null
	transferProgress: TransferProgress | null
	/** Each recipient's own progress and outcome, keyed by endpoint id. */
	peerProgress: Record<string, PeerProgress>
	/** Who the current send goes to; null = not sending to recipients. Kept here so leaving Send does not lose it. */
	recipients: string[] | null
	/** Per recipient: whether its invite was delivered. */
	results: Record<string, boolean>
	/** Per recipient: the ticket its invite was offered on. Matching the current ticket means it is not offered again. */
	invites: Record<string, string>

	// UI flags
	isLoading: boolean
	copySuccess: boolean
	isBroadcastMode: boolean
	alertDialog: AlertDialogState
	activeConnectionCount: number
	/** Paired device to offer the next share to without asking (share-sheet shortcut or Resume). */
	pendingSendTarget: string | null

	// Actions
	setViewState: (state: SenderViewState) => void
	setTicket: (ticket: string | null) => void
	setSelectedPaths: (paths: string[]) => void
	addSelectedPaths: (paths: string[]) => void
	removeSelectedPaths: (paths: string[]) => void
	setSelectedPath: (path: string | null) => void
	setPathType: (type: 'file' | 'directory' | null) => void
	setThumbnailUrl: (url: string | null) => void
	setTransferMetadata: (metadata: TransferMetadata | null) => void
	setTransferProgress: (progress: TransferProgress | null) => void
	setPeerProgress: (progress: PeerProgress) => void
	clearPeerProgress: () => void
	setRecipients: (recipients: string[] | null) => void
	setResults: (results: Record<string, boolean>) => void
	markInvited: (id: string, ticket: string) => void
	forgetInvites: (ids: string[]) => void
	setIsLoading: (loading: boolean) => void
	setCopySuccess: (success: boolean) => void
	setIsBroadcastMode: (enabled: boolean) => void
	toggleBroadcastMode: () => void
	setAlertDialog: (dialog: AlertDialogState) => void
	setActiveConnectionCount: (count: number) => void
	setPendingSendTarget: (endpointId: string | null) => void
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
	pendingSendTarget: null,
	setPendingSendTarget: (pendingSendTarget) => set({ pendingSendTarget }),
	thumbnailUrl: null,
	transferMetadata: null,
	transferProgress: null,
	peerProgress: {},
	recipients: null,
	results: {},
	invites: {},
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
	setPathType: (pathType) => set({ pathType }),
	setThumbnailUrl: (thumbnailUrl) => set({ thumbnailUrl }),
	setTransferMetadata: (transferMetadata) => {
		set({ transferMetadata })
	},
	setTransferProgress: (transferProgress) => set({ transferProgress }),
	setPeerProgress: (progress) =>
		set((state) => {
			const prev = state.peerProgress[progress.endpointId]
			const relaySince =
				progress.route === 'relay'
					? (prev?.relaySince ?? Date.now())
					: undefined
			return {
				peerProgress: {
					...state.peerProgress,
					[progress.endpointId]: { ...progress, relaySince },
				},
			}
		}),
	clearPeerProgress: () => set({ peerProgress: {} }),
	setRecipients: (recipients) => set({ recipients }),
	setResults: (results) => set({ results }),
	markInvited: (id, ticket) =>
		set((state) => ({ invites: { ...state.invites, [id]: ticket } })),
	forgetInvites: (ids) =>
		set((state) => {
			const invites = { ...state.invites }
			for (const id of ids) delete invites[id]
			return { invites }
		}),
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
			thumbnailUrl: null,
			transferMetadata: null,
			transferProgress: null,
			peerProgress: {},
			// Only teardown reaches here; a finished transfer keeps them for the Sent screen.
			recipients: null,
			results: {},
			invites: {},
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
