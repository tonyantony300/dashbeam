import { create } from 'zustand'

/** Android/iOS cache copy progress for both share-sheet and manual picks. Runtime-only. */
type CopyProgressState = {
	isCopying: boolean
	fileName: string
	progress: number
	totalBytes: string
	cancel: (() => Promise<void>) | null
	begin: (fileName: string, totalBytes: string) => void
	setProgress: (progress: number) => void
	setCancel: (cancel: (() => Promise<void>) | null) => void
	end: () => void
}

export const useCopyProgressStore = create<CopyProgressState>()((set) => ({
	isCopying: false,
	fileName: '',
	progress: 0,
	totalBytes: '0',
	cancel: null,
	begin: (fileName, totalBytes) =>
		set({ isCopying: true, fileName, totalBytes, progress: 0 }),
	setProgress: (progress) => set({ progress }),
	setCancel: (cancel) => set({ cancel }),
	end: () =>
		set({
			isCopying: false,
			fileName: '',
			progress: 0,
			totalBytes: '0',
			cancel: null,
		}),
}))
