import { useIsContextMenuSupported } from '@/hooks/use-context-menu-support'
import { IS_MACOS } from '@/lib/platform'
import { ContextMenuToggle } from './context-menu-toggle'
import { MinimizeSystemTray } from './minimize-system-tray'
import { StartOnStartup } from './start-on-startup'

/** Desktop background behaviour, one switch row each. Renders rows for a ListGroup. */
export function SystemTray() {
	const { data: contextMenuSupported = false } = useIsContextMenuSupported()
	return (
		<>
			<StartOnStartup />
			{/* macOS never quits on window close, so there is nothing to decide. */}
			{!IS_MACOS && <MinimizeSystemTray />}
			{/* `ShowProgressOnIcon` is not rendered — nothing implements
			    progress-on-icon yet. Kept so restoring it is a one-liner. */}
			{contextMenuSupported && <ContextMenuToggle />}
		</>
	)
}
