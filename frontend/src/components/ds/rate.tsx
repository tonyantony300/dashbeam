import { ArrowDown, ArrowUp } from '@gravity-ui/icons'
import { Icon } from './icon'

/** A speed with its direction: down = info (incoming), up = success (outgoing). */
export function Rate({ dir, value }: { dir: 'down' | 'up'; value: string }) {
	return (
		<span className="inline-flex items-center gap-1 tabular-nums">
			<Icon
				icon={dir === 'down' ? ArrowDown : ArrowUp}
				size="xs"
				className={dir === 'down' ? 'text-info' : 'text-success'}
			/>
			{value}
		</span>
	)
}
