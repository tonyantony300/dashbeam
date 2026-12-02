import { useEffect, useRef } from 'react'
import { useNavigate } from 'react-router-dom'
import { useSenderContext } from '@/components/sender/SenderProvider'
import { invoke, listen } from '@/lib/platform-api'
import { useSenderStore } from '@/store/sender-store'

/**
 * A file opened with DashBeam (the OS "Open with" or a launch argument) becomes
 * the Send selection, replacing what was there. RootLayout mounts it app-wide.
 */
export function useLaunchIntent(): void {
	const { handleFilesSelect } = useSenderContext()
	const navigate = useNavigate()
	// Read through a ref so the listener is set up once, not per render.
	const latest = useRef({ handleFilesSelect, navigate })
	latest.current = { handleFilesSelect, navigate }

	useEffect(() => {
		const applyIntent = (path: string) => {
			// A live share keeps its selection; the file is ignored, not appended to it.
			if (useSenderStore.getState().viewState !== 'IDLE') return
			const { handleFilesSelect, navigate } = latest.current
			navigate('/')
			void handleFilesSelect([path], undefined, { replace: true })
		}

		invoke<string | null>('check_launch_intent')
			.then((path) => {
				if (path) applyIntent(path)
			})
			.catch((e) => console.error('Failed to check launch intent:', e))

		const unlistenPromise = listen<string>('launch-intent', (event) => {
			if (event.payload) applyIntent(event.payload)
		})

		return () => {
			void unlistenPromise.then((unlisten) => unlisten())
		}
	}, [])
}
