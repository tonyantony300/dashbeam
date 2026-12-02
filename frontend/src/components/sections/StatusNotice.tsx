import {
	CheckCircleIcon,
	InfoIcon,
	WarningCircleIcon,
	WarningIcon,
} from '@phosphor-icons/react'
import type { ReactNode } from 'react'
import {
	Alert,
	AlertAction,
	AlertDescription,
	AlertTitle,
} from '@/components/ui/alert'

const icons = {
	info: InfoIcon,
	success: CheckCircleIcon,
	warning: WarningIcon,
	error: WarningCircleIcon,
}

/** Outcome or problem, said where the person is looking, with what happens next. */
export function StatusNotice({
	tone,
	title,
	children,
	action,
}: {
	tone: keyof typeof icons
	title: string
	children?: ReactNode
	action?: ReactNode
}) {
	const Icon = icons[tone]
	return (
		<Alert variant={tone} className="rounded-2xl">
			<Icon weight="fill" />
			<AlertTitle>{title}</AlertTitle>
			{children && <AlertDescription>{children}</AlertDescription>}
			{action && <AlertAction>{action}</AlertAction>}
		</Alert>
	)
}
