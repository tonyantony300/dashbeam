import { Check } from '@gravity-ui/icons'
import { cn } from '@/lib/utils'
import { Icon } from './icon'

/**
 * 20px square check mark for picking rows (Send's device list). Visual only:
 * the row it sits in carries role="checkbox" and the click.
 */
export function CheckMark({
	checked,
	className,
}: {
	checked: boolean
	className?: string
}) {
	return (
		<span
			aria-hidden
			className={cn(
				'inline-flex size-5 shrink-0 items-center justify-center rounded-[6px] border transition-colors duration-150',
				checked
					? 'border-foreground bg-foreground text-primary-foreground'
					: 'border-line-strong bg-raised',
				className
			)}
		>
			{checked ? <Icon icon={Check} size="xs" /> : null}
		</span>
	)
}
